//! Lists of commits: of a file, of some lines, of a person, of a branch or by a search.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::{ASSISTANTS, FIELD, FORMAT, GitError, command, output, parse_commit};
use crate::model::Commit;

/// Which commits to list. Everything that is set must hold.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    /// Commits that touched this file or folder, relative to the root. Empty is the whole of it.
    pub path: PathBuf,
    /// Commits of this person.
    pub author: Option<String>,
    /// Commits that touched these lines of the file, from 1, as they are in the last commit.
    pub lines: Option<(u32, u32)>,
    /// Commits that this branch, tag or range has. Without it, those of the current branch.
    pub reference: Option<String>,
    /// Commits found by a text.
    pub search: Option<Search>,
}

/// Where to look for a text, in all the branches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Search {
    /// In the message, ignoring case.
    Message(String),
    /// In the name or the address of the author, ignoring case.
    Author(String),
    /// In the path of the files.
    File(String),
    /// In what was added or removed.
    Change(String),
    /// The beginning of the hash.
    Hash(String),
    /// Co-written by an assistant.
    Assisted,
}

impl Search {
    /// Reads what the user typed: `@` for a person, `?` for a file, `~` for a change, `#` for a
    /// hash and nothing for the message. `None` if there is nothing to look for.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let mut letters = text.chars();
        let kind = letters.next()?;
        let rest = letters.as_str().trim().to_owned();
        if text.eq_ignore_ascii_case("@ai") {
            return Some(Self::Assisted);
        }
        let search = match kind {
            '@' => Self::Author(rest),
            '?' => Self::File(rest),
            '~' => Self::Change(rest),
            '#' => Self::Hash(rest),
            _ => Self::Message(text.to_owned()),
        };
        let (Self::Message(text)
        | Self::Author(text)
        | Self::File(text)
        | Self::Change(text)
        | Self::Hash(text)) = &search
        else {
            return Some(search);
        };
        (!text.is_empty()).then_some(search)
    }
}

/// A commit in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The commit.
    pub commit: Commit,
    /// Lines added to what the list is about.
    pub added: u32,
    /// Lines removed from it.
    pub removed: u32,
    /// The first file it touched there, with the name it had then.
    pub path: Option<PathBuf>,
}

/// The last `limit` commits that pass the filter, from the newest. A file is followed through
/// its renames.
///
/// # Errors
///
/// See [`GitError`].
pub fn commits(root: &Path, filter: &Filter, limit: usize) -> Result<Vec<Entry>, GitError> {
    let mut command = command(root);
    if matches!(filter.search, Some(Search::File(_))) {
        // There the path is a pattern.
        command.arg("--no-literal-pathspecs");
    }
    command
        .args(["log", "-z", "--no-show-signature", "--no-color"])
        .args(["--no-ext-diff", "--no-textconv", "--relative"])
        .arg(format!("--format=%x01{FORMAT}"))
        .arg(format!("--max-count={limit}"));
    // Names and texts are not patterns.
    command.arg("--fixed-strings");
    if let Some(author) = &filter.author {
        command.arg(format!("--author={author}"));
    }
    match &filter.lines {
        Some((from, to)) => {
            let path = filter.path.display();
            command.args(["-s".into(), format!("-L{from},{to}:{path}")]);
        }
        None => {
            command.arg("--numstat");
            if root.join(&filter.path).is_file() && !filter.path.as_os_str().is_empty() {
                command.arg("--follow");
            }
        }
    }
    let mut pathspec = (!filter.path.as_os_str().is_empty()).then(|| filter.path.clone());
    let mut start = filter.reference.clone();
    match &filter.search {
        Some(Search::Message(text)) => {
            command.args(["--regexp-ignore-case".into(), format!("--grep={text}")]);
        }
        Some(Search::Author(text)) => {
            command.args(["--regexp-ignore-case".into(), format!("--author={text}")]);
        }
        Some(Search::Change(text)) => {
            command.arg(format!("-S{text}"));
        }
        Some(Search::File(text)) => {
            // The text in the pattern is not one.
            let text: String = text
                .chars()
                .flat_map(|char| match char {
                    '*' | '?' | '[' | ']' | '\\' => vec!['\\', char],
                    char => vec![char],
                })
                .collect();
            pathspec = Some(format!(":(icase)*{text}*").into());
        }
        Some(Search::Hash(text)) => {
            command.arg("--no-walk");
            start = Some(text.clone());
        }
        Some(Search::Assisted) => {
            command.arg("--regexp-ignore-case");
            let grep = |name| format!("--grep=Co-authored-by: {name}");
            command.args(ASSISTANTS.map(grep));
        }
        None => {}
    }
    if filter.search.is_some() && start.is_none() {
        command.args(["--branches", "--remotes", "--tags"]);
    }
    // An option in the place of the name would be obeyed.
    command.arg("--end-of-options");
    command.args(start);
    if filter.lines.is_none() {
        command.arg("--").args(pathspec);
    }
    let mut entries = parse_entries(&output(&mut command)?);
    if let Some(author) = &filter.author {
        // Git also finds `Ana` in `Juliana`.
        entries.retain(|entry| entry.commit.author == *author);
    }
    Ok(entries)
}

/// Each commit starts with `\x01`. After its header come its files, with the lines added and
/// removed; of a renamed one, both names come apart.
fn parse_entries(output: &str) -> Vec<Entry> {
    let parse = |text: &str| {
        let mut parts = text.split('\0').map(|part| part.trim_start_matches('\n'));
        let mut entry = Entry {
            commit: parse_commit(parts.next()?)?,
            added: 0,
            removed: 0,
            path: None,
        };
        while let Some(part) = parts.next() {
            let mut fields = part.splitn(3, '\t');
            let (Some(added), Some(removed), Some(path)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            // Binary files have `-`.
            entry.added += added.parse().unwrap_or(0);
            entry.removed += removed.parse().unwrap_or(0);
            let path = if path.is_empty() {
                parts.nth(1).unwrap_or_default()
            } else {
                path
            };
            entry.path.get_or_insert_with(|| PathBuf::from(path));
        }
        Some(entry)
    };
    output.split('\u{1}').filter_map(parse).collect()
}

/// A commit of the graph of all the branches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphRow {
    /// The commit.
    pub commit: Commit,
    /// Hashes of the commits it comes from, the one of its own branch first.
    pub parents: Vec<String>,
    /// Branches and tags that point to it, by their whole names: `refs/heads/main`.
    pub refs: Vec<String>,
}

/// The last `limit` commits of all the branches, each one before its parents.
///
/// # Errors
///
/// See [`GitError`].
pub fn graph(root: &Path, limit: usize) -> Result<Vec<GraphRow>, GitError> {
    let mut command = command(root);
    command
        .args(["log", "--topo-order", "--decorate=full"])
        .args(["--no-show-signature", "--no-color"])
        .arg(format!("--format={FORMAT}%x1f%D%x1f%P"))
        .arg(format!("--max-count={limit}"))
        .args(["--branches", "--remotes", "--tags", "HEAD", "--"]);
    Ok(output(&mut command)?
        .lines()
        .filter_map(parse_graph)
        .collect())
}

fn parse_graph(line: &str) -> Option<GraphRow> {
    let (rest, parents) = line.rsplit_once(FIELD)?;
    let (commit, refs) = rest.rsplit_once(FIELD)?;
    Some(GraphRow {
        commit: parse_commit(commit)?,
        parents: parents.split_whitespace().map(str::to_owned).collect(),
        refs: refs
            .split(", ")
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect(),
    })
}

/// Someone who made commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contributor {
    /// Name, after the `.mailmap` of the repository.
    pub name: String,
    /// How many.
    pub commits: usize,
    /// Time of the first one, in seconds since 1970.
    pub first: i64,
    /// Time of the last one.
    pub last: i64,
}

/// Everyone who touched `path`, relative to `root`, from who has the most commits. The whole
/// history counts.
///
/// # Errors
///
/// See [`GitError`].
pub fn contributors(root: &Path, path: &Path) -> Result<Vec<Contributor>, GitError> {
    let mut command = command(root);
    command.args(["log", "--no-show-signature", "--format=%aN%x1f%at", "--"]);
    if !path.as_os_str().is_empty() {
        command.arg(path);
    }
    let output = output(&mut command)?;
    let mut people: BTreeMap<&str, Contributor> = BTreeMap::new();
    for line in output.lines() {
        let Some((name, time)) = line.split_once(FIELD) else {
            continue;
        };
        let time = time.parse().unwrap_or_default();
        let person = people.entry(name).or_insert_with(|| Contributor {
            name: name.to_owned(),
            commits: 0,
            first: time,
            last: time,
        });
        person.commits += 1;
        person.first = person.first.min(time);
        person.last = person.last.max(time);
    }
    let mut people: Vec<_> = people.into_values().collect();
    people.sort_by_key(|person| std::cmp::Reverse(person.commits));
    Ok(people)
}

/// Runs a command that lists hashes or names, one in each line.
pub(super) fn first_line(command: &mut Command) -> Result<String, GitError> {
    let output = output(command)?;
    Ok(output.lines().next().unwrap_or_default().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_sum_the_files_and_know_renames() {
        let output = "\u{1}a\u{1f}Ana\u{1f}9\u{1f}\u{1f}One\0\n1\t2\tx y.rs\x003\t0\tb.rs\0\
            \u{1}b\u{1f}Bia\u{1f}8\u{1f}\u{1f}Two\0\n-\t-\t\0old.rs\0new.rs\0\u{1}c\u{1f}Bia\u{1f}7\u{1f}\u{1f}Three\0";
        let entries = parse_entries(output);
        let found: Vec<_> = entries
            .iter()
            .map(|entry| {
                let path = entry.path.as_ref().map(|path| path.display().to_string());
                (entry.added, entry.removed, path)
            })
            .collect();
        assert_eq!(
            found,
            [
                (4, 2, Some("x y.rs".to_owned())),
                (0, 0, Some("new.rs".to_owned())),
                (0, 0, None),
            ]
        );
    }

    #[test]
    fn graph_rows_have_parents_and_names() {
        let line = "abc\u{1f}Ana\u{1f}9\u{1f}\u{1f}One\u{1f}HEAD -> main, tag: v1\u{1f}def 012";
        let row = parse_graph(line);
        let row = row.map(|row| (row.parents.len(), row.refs.len()));
        assert_eq!(row, Some((2, 2)));
    }
    #[test]
    fn the_first_letter_says_where_to_search() {
        let text = String::from;
        assert_eq!(
            Search::parse("fix it"),
            Some(Search::Message(text("fix it")))
        );
        assert_eq!(Search::parse("@ana"), Some(Search::Author(text("ana"))));
        assert_eq!(Search::parse("? a.rs "), Some(Search::File(text("a.rs"))));
        assert_eq!(Search::parse("~fn a"), Some(Search::Change(text("fn a"))));
        assert_eq!(Search::parse("#1ab"), Some(Search::Hash(text("1ab"))));
        assert_eq!(Search::parse("@ "), None);
        assert_eq!(Search::parse(""), None);
    }
}
