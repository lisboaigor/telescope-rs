//! Who changed what, when and why, asked to the `git` program. It only reads: it takes no
//! lock, and nothing the repository configures (filters, external diffs, monitors) runs.

use crate::model::Assisted;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

pub use disk::{Hunk, changes, committed_line, hunks};
pub use link::{Page, link};
pub use log::{Contributor, Entry, Filter, GraphRow, Search, commits, contributors, graph};
pub use refs::{RefKind, Reference, Worktree, references, stashes, worktrees};
pub use review::{
    Since, default_branch, files_at, head, is_in_head, lines_of, resolve, since, text_at, whole,
};

mod disk;
mod link;
mod log;
mod refs;
mod review;

use crate::model::{Commit, Languages};
use crate::source::{self, Source};

/// Between the fields of a commit in the output of `git log`.
const FIELD: char = '\u{1f}';
/// Hash, author, time and subject, for `--format`.
pub(crate) const FORMAT: &str = "%H%x1f%aN%x1f%at%x1f\
%(trailers:key=Co-authored-by,valueonly,separator=%x2C)%x1f%s";
/// Rows of a diff that are kept: past this it is generated code, or not to be read.
const MAX_LINES: usize = 20_000;

/// Why git did not answer.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    /// Git did not run.
    #[error("could not run git")]
    NotRun(#[from] io::Error),
    /// Git refused: no repository, no commit, or a file it does not know.
    #[error("git: {0}")]
    Refused(String),
}

/// Who changed each line of a file last.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blame {
    /// Commits, without repetition.
    pub commits: Vec<Commit>,
    /// For each line, its position in `commits`; `None` if it is not committed yet.
    pub lines: Vec<Option<usize>>,
}

/// What a commit changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Patch {
    /// The commit. `None` for a comparison and for what is not committed.
    pub commit: Option<Commit>,
    /// The message below its first line.
    pub body: String,
    /// The changes, against the first parent.
    pub lines: Vec<PatchLine>,
    /// It is too long, and the end is missing.
    pub is_cut: bool,
}

/// A row of a diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchLine {
    /// What it is.
    pub kind: PatchKind,
    /// Text, without the sign. For [`PatchKind::File`], the path.
    pub text: String,
    /// Line in the file after the commit, from 1.
    pub number: Option<u32>,
}

/// What a row of a diff is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchKind {
    /// Where the changes of a file start.
    File,
    /// Renamed, deleted, binary and the like.
    Note,
    /// Where a group of changes starts.
    Hunk,
    /// Added line.
    Added,
    /// Removed line.
    Removed,
    /// Line that did not change.
    Context,
}

/// `git` in `root`, reading only.
pub(crate) fn command(root: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .args(["--no-pager", "--no-optional-locks", "--literal-pathspecs"])
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false"])
        .current_dir(root);
    command
}

/// Runs and returns the output.
pub(crate) fn output(command: &mut Command) -> Result<String, GitError> {
    let output = command.output()?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let message = String::from_utf8_lossy(&output.stderr);
    let message = message.lines().next().unwrap_or("nothing found");
    let message = message.strip_prefix("fatal: ").unwrap_or(message);
    Err(GitError::Refused(message.to_owned()))
}

/// Reads a commit written with [`FORMAT`].
pub(crate) fn parse_commit(text: &str) -> Option<Commit> {
    let mut fields = text.splitn(5, FIELD);
    Some(Commit {
        hash: fields.next()?.trim().to_owned(),
        author: fields.next()?.to_owned(),
        time: fields.next()?.parse().ok()?,
        assistant: assistant(fields.next()?),
        subject: fields.next()?.to_owned(),
    })
}

/// The assistants that sign the commits they help with, by the names they sign with.
pub(crate) const ASSISTANTS: [&str; 8] = [
    "Claude", "Copilot", "Cursor", "Codex", "Gemini", "Devin", "aider", "Windsurf",
];

/// The assistant among who co-wrote a commit.
fn assistant(authors: &str) -> Option<String> {
    let found = authors.split(',').find_map(|author| {
        let author = author.trim().to_lowercase();
        let mut names = ASSISTANTS.iter();
        names.find(|name| author.starts_with(&name.to_lowercase()))
    });
    found.map(|name| (*name).to_owned())
}

/// Counts, among the commits after `since`, the ones an assistant co-wrote. Only the ones that
/// say so can be known.
///
/// # Errors
///
/// See [`GitError`].
pub fn assisted(root: &Path, since: &str) -> Result<Assisted, GitError> {
    let mut command = command(root);
    command
        .args(["log", "--no-show-signature", "--no-color"])
        .arg("--format=%(trailers:key=Co-authored-by,valueonly,separator=%x2C)")
        .args(["--end-of-options", &format!("{since}..HEAD"), "--"]);
    let output = output(&mut command)?;
    let found: Vec<String> = output.lines().filter_map(assistant).collect();
    let mut names = found.clone();
    names.sort();
    names.dedup();
    Ok(Assisted {
        commits: output.lines().count(),
        assisted: found.len(),
        names,
    })
}

/// Who changed each line of `path`, relative to `root`, at a commit or as it is on the disk
/// now.
///
/// # Errors
///
/// See [`GitError`].
pub fn blame(root: &Path, path: &Path, hash: Option<&str>) -> Result<Blame, GitError> {
    let mut command = match hash {
        Some(_) => command(root),
        None => disk::reading_disk(root),
    };
    command.args(["blame", "--porcelain", "--no-textconv"]);
    if let Some(hash) = hash {
        // Here git takes no `--end-of-options`: an option in the place of the hash is refused.
        if !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(GitError::Refused(format!("{hash} is not a commit")));
        }
        command.arg(hash);
    }
    command.arg("--").arg(path);
    Ok(parse_blame(&output(&mut command)?))
}

/// In the porcelain format each line of the file comes after a header with the hash; the
/// first time a hash appears, the facts about the commit come in between.
fn parse_blame(output: &str) -> Blame {
    let mut blame = Blame::default();
    let mut known: HashMap<&str, usize> = HashMap::new();
    let mut hash: Option<&str> = None;
    let mut current: Option<Commit> = None;
    for line in output.lines() {
        let Some(own) = hash else {
            let own = line.split(' ').next().unwrap_or_default();
            hash = Some(own);
            current = (!known.contains_key(own)).then(|| Commit {
                hash: own.to_owned(),
                author: String::new(),
                time: 0,
                assistant: None,
                subject: String::new(),
            });
            continue;
        };
        if line.starts_with('\t') {
            // A hash of zeros is what was not committed.
            let is_committed = own.bytes().any(|byte| byte != b'0');
            if let Some(commit) = current.take().filter(|_| is_committed) {
                known.insert(own, blame.commits.len());
                blame.commits.push(commit);
            }
            blame.lines.push(known.get(own).copied());
            hash = None;
        } else if let Some(commit) = &mut current {
            match line.split_once(' ') {
                Some(("author", name)) => commit.author = name.to_owned(),
                Some(("author-time", time)) => commit.time = time.parse().unwrap_or_default(),
                Some(("summary", subject)) => commit.subject = subject.to_owned(),
                _ => {}
            }
        }
    }
    blame
}

/// A file, relative to `root`, as it was at a commit.
///
/// # Errors
///
/// See [`GitError`].
pub fn file_at(
    root: &Path,
    languages: &Languages,
    hash: &str,
    path: &Path,
) -> Result<Source, GitError> {
    let mut command = command(root);
    command
        .args(["cat-file", "blob", "--end-of-options"])
        .arg(format!("{hash}:./{}", path.display()));
    let text = output(&mut command)?;
    Ok(source::analyze(languages, languages.of(path), &text))
}

/// How the current branch and another one differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparison {
    /// Commits only the current branch has.
    pub here: Vec<Entry>,
    /// Commits only the other one has.
    pub there: Vec<Entry>,
    /// What the current branch changed since they parted.
    pub patch: Patch,
}

/// Compares the current branch with a branch, tag or commit, with up to `limit` commits of
/// each side.
///
/// # Errors
///
/// See [`GitError`].
pub fn compare(root: &Path, other: &str, limit: usize) -> Result<Comparison, GitError> {
    let side = |range: String| {
        let filter = Filter {
            reference: Some(range),
            ..Filter::default()
        };
        commits(root, &filter, limit)
    };
    let mut command = command(root);
    command.arg("diff").args(patch_options());
    command.args(["--end-of-options", &format!("{other}...HEAD"), "--"]);
    let (lines, is_cut) = parse_diff(&output(&mut command)?, MAX_LINES);
    Ok(Comparison {
        here: side(format!("{other}..HEAD"))?,
        there: side(format!("HEAD..{other}"))?,
        patch: Patch {
            commit: None,
            body: String::new(),
            lines,
            is_cut,
        },
    })
}

/// Options for a diff that [`parse_diff`] can read.
fn patch_options() -> [&'static str; 7] {
    [
        "--patch",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ]
}

/// The message and the changes of a commit, with paths relative to `root`. Of a merge, what
/// it brought to the branch.
///
/// # Errors
///
/// See [`GitError`].
pub fn show(root: &Path, hash: &str) -> Result<Patch, GitError> {
    let mut command = command(root);
    command
        .args(["show", "--no-show-signature"])
        .args(patch_options())
        .arg("--diff-merges=first-parent")
        .arg(format!("--format={FORMAT}%x00%b%x00"))
        // An option in the place of the hash would be obeyed.
        .arg("--end-of-options")
        .args([OsStr::new(hash), OsStr::new("--")]);
    parse_patch(&output(&mut command)?)
        .ok_or_else(|| GitError::Refused(format!("{hash} is not a commit")))
}

fn parse_patch(output: &str) -> Option<Patch> {
    let mut parts = output.splitn(3, '\0');
    let commit = parse_commit(parts.next()?)?;
    let body = parts.next()?.trim().to_owned();
    let (lines, is_cut) = parse_diff(parts.next().unwrap_or_default(), MAX_LINES);
    Some(Patch {
        commit: Some(commit),
        body,
        lines,
        is_cut,
    })
}

/// The rows of a diff, and whether the end was left out.
fn parse_diff(diff: &str, most: usize) -> (Vec<PatchLine>, bool) {
    let mut lines = Vec::new();
    // Line of the new file, inside a group of changes.
    let mut next: Option<u32> = None;
    let mut all = diff.lines().skip_while(|line| line.is_empty());
    for line in all.by_ref().take(most) {
        if let Some(paths) = line.strip_prefix("diff --git ") {
            let path = paths
                .rfind(" b/")
                .map_or(paths, |index| &paths[index + 3..]);
            next = None;
            lines.push(PatchLine {
                kind: PatchKind::File,
                text: path.to_owned(),
                number: None,
            });
            continue;
        }
        if line.starts_with("@@ ") {
            next = hunk_start(line);
            lines.push(PatchLine {
                kind: PatchKind::Hunk,
                text: line.to_owned(),
                number: None,
            });
            continue;
        }
        let Some(number) = next else {
            // The paths are already in the row of the file.
            let is_noise = ["index ", "--- ", "+++ "]
                .iter()
                .any(|start| line.starts_with(start));
            if !is_noise {
                lines.push(PatchLine {
                    kind: PatchKind::Note,
                    text: line.to_owned(),
                    number: None,
                });
            }
            continue;
        };
        let (kind, text) = match line.split_at_checked(1) {
            Some(("+", text)) => (PatchKind::Added, text),
            Some(("-", text)) => (PatchKind::Removed, text),
            Some((" ", text)) => (PatchKind::Context, text),
            // `\ No newline at end of file`.
            _ => (PatchKind::Note, line),
        };
        let is_in_file = matches!(kind, PatchKind::Added | PatchKind::Context);
        lines.push(PatchLine {
            kind,
            text: text.to_owned(),
            number: is_in_file.then_some(number),
        });
        if is_in_file {
            next = Some(number + 1);
        }
    }
    (lines, all.next().is_some())
}

/// First line in the new file: 7 in `@@ -5,2 +7,3 @@ fn a()`.
fn hunk_start(line: &str) -> Option<u32> {
    let after = line.split(" +").nth(1)?;
    let number = after.split([',', ' ']).next()?;
    number.parse().ok()
}

impl Blame {
    /// Who wrote the lines from `from` to `to`, counted from 1: the newest commit there and how
    /// many lines each person has, from the most.
    #[must_use]
    pub fn between(&self, from: u32, to: u32) -> (Option<&Commit>, Vec<(&str, usize)>) {
        let start = (from.saturating_sub(1) as usize).min(self.lines.len());
        let end = (to as usize).clamp(start, self.lines.len());
        let lines = self.lines[start..end].iter().flatten();
        let mut last: Option<&Commit> = None;
        let mut authors: HashMap<&str, usize> = HashMap::new();
        for commit in lines.filter_map(|&index| self.commits.get(index)) {
            if last.is_none_or(|last| last.time < commit.time) {
                last = Some(commit);
            }
            *authors.entry(&commit.author).or_default() += 1;
        }
        let mut authors: Vec<_> = authors.into_iter().collect();
        authors.sort_by_key(|&(name, lines)| (std::cmp::Reverse(lines), name));
        (last, authors)
    }
}

impl Patch {
    /// Paths it touches, in the order of the diff.
    pub fn files(&self) -> impl Iterator<Item = PathBuf> {
        let files = self.lines.iter();
        files
            .filter(|line| line.kind == PatchKind::File)
            .map(|line| PathBuf::from(&line.text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blame_reads_each_commit_once() {
        let zeros = "0".repeat(40);
        let output = format!(
            "aaa1 1 1 2\nauthor Ana Lima\nauthor-time 100\nsummary First: one\nfilename a\n\tfn a\n\
             aaa1 2 2\n\tauthor not a header\n\
             {zeros} 3 3 1\nauthor Not Committed Yet\nauthor-time 9\nsummary x\n\tnew\n\
             bbb2 4 4 1\nauthor Bia\nauthor-time 200\nsummary Second\n\t\n"
        );
        let blame = parse_blame(&output);
        assert_eq!(blame.lines, [Some(0), Some(0), None, Some(1)]);
        let commits: Vec<_> = blame
            .commits
            .iter()
            .map(|commit| (commit.author.as_str(), commit.time, commit.subject.as_str()))
            .collect();
        assert_eq!(
            commits,
            [("Ana Lima", 100, "First: one"), ("Bia", 200, "Second")]
        );
    }

    #[test]
    fn patches_know_the_line_of_each_row() {
        let output = "aaa\u{1f}Ana\u{1f}100\u{1f}\u{1f}Subject\0The body.\n\0\n\
            diff --git a/x y.rs b/x y.rs\nindex 1..2 100644\n--- a/x y.rs\n+++ b/x y.rs\n\
            @@ -5,2 +7,3 @@ fn a()\n same\n-old\n+--- new\n+more\n\
            diff --git a/gone b/gone\ndeleted file mode 100644\n@@ -1 +0,0 @@\n-x\n\\ No newline\n";
        let patch = parse_patch(output).unwrap();
        assert_eq!((patch.body.as_str(), patch.is_cut), ("The body.", false));
        let rows: Vec<_> = patch
            .lines
            .iter()
            .map(|line| (line.kind, line.text.as_str(), line.number))
            .collect();
        assert_eq!(
            rows,
            [
                (PatchKind::File, "x y.rs", None),
                (PatchKind::Hunk, "@@ -5,2 +7,3 @@ fn a()", None),
                (PatchKind::Context, "same", Some(7)),
                (PatchKind::Removed, "old", None),
                (PatchKind::Added, "--- new", Some(8)),
                (PatchKind::Added, "more", Some(9)),
                (PatchKind::File, "gone", None),
                (PatchKind::Note, "deleted file mode 100644", None),
                (PatchKind::Hunk, "@@ -1 +0,0 @@", None),
                (PatchKind::Removed, "x", None),
                (PatchKind::Note, "\\ No newline", None),
            ]
        );
    }
}
