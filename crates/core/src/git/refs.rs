//! What points to commits: branches, tags, stashes and worktrees.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{FIELD, FORMAT, GitError, command, output, parse_commit};
use crate::model::Commit;

/// Something with a name that points to a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    /// What it is.
    pub kind: RefKind,
    /// Short name, such as `main`, `origin/main`, `v1.0` or `stash@{0}`.
    pub name: String,
    /// The commit.
    pub commit: Commit,
    /// The branch or the worktree in use.
    pub is_current: bool,
    /// Remote branch it follows and how far it is from it: `ahead 2, behind 1`, or empty.
    pub upstream: Option<(String, String)>,
}

/// Kinds of [`Reference`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefKind {
    /// Local branch.
    Branch,
    /// Branch of a remote, as it was the last time it was fetched.
    Remote,
    /// Tag.
    Tag,
}

/// Branches and tags of a kind, from the newest.
///
/// # Errors
///
/// See [`GitError`].
pub fn references(root: &Path, kind: RefKind) -> Result<Vec<Reference>, GitError> {
    let folder = match kind {
        RefKind::Branch => "refs/heads",
        RefKind::Remote => "refs/remotes",
        RefKind::Tag => "refs/tags",
    };
    // `*` is what an annotated tag points to.
    let fields = [
        "refname:short",
        "symref",
        "HEAD",
        "upstream:short",
        "upstream:track,nobracket",
        "*objectname",
        "objectname",
        "authorname",
        "taggername",
        "creatordate:unix",
        "contents:subject",
    ];
    let format: Vec<_> = fields.iter().map(|field| format!("%({field})")).collect();
    let mut command = command(root);
    command
        .args(["for-each-ref", "--sort=-creatordate"])
        .arg(format!("--format={}", format.join("%1f")))
        .arg(folder);
    let output = output(&mut command)?;
    let parse = |line| parse_reference(kind, line);
    Ok(output.lines().filter_map(parse).collect())
}

fn parse_reference(kind: RefKind, line: &str) -> Option<Reference> {
    let fields: Vec<&str> = line.splitn(11, FIELD).collect();
    let [
        name,
        symref,
        head,
        upstream,
        track,
        peeled,
        own,
        author,
        tagger,
        time,
        subject,
    ] = fields.try_into().ok()?;
    // `origin/HEAD` only repeats another one.
    if !symref.is_empty() {
        return None;
    }
    let or = |first: &str, second: &str| if first.is_empty() { second } else { first }.to_owned();
    Some(Reference {
        kind,
        name: name.to_owned(),
        commit: Commit {
            hash: or(peeled, own),
            author: or(author, tagger),
            time: time.parse().unwrap_or_default(),
            assistant: None,
            subject: subject.to_owned(),
        },
        is_current: head == "*",
        upstream: (!upstream.is_empty()).then(|| (upstream.to_owned(), track.to_owned())),
    })
}

/// Changes put aside, from the newest. The name is what git calls each one: `stash@{0}`.
///
/// # Errors
///
/// See [`GitError`].
pub fn stashes(root: &Path) -> Result<Vec<(String, Commit)>, GitError> {
    let mut command = command(root);
    command
        .args(["stash", "list", "-z", "--no-show-signature"])
        .arg(format!("--format=%gd%x01{FORMAT}"));
    let output = output(&mut command)?;
    let parse = |text: &str| {
        let (name, commit) = text.split_once('\u{1}')?;
        Some((name.to_owned(), parse_commit(commit)?))
    };
    Ok(output.split('\0').filter_map(parse).collect())
}

/// A folder with the repository checked out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    /// Where it is.
    pub path: PathBuf,
    /// Commit it is on.
    pub hash: String,
    /// Branch it is on, if it is on one.
    pub branch: Option<String>,
}

/// Every worktree of the repository. The first one is the main one.
///
/// # Errors
///
/// See [`GitError`].
pub fn worktrees(root: &Path) -> Result<Vec<Worktree>, GitError> {
    let mut command = command(root);
    command.args(["worktree", "list", "--porcelain"]);
    Ok(parse_worktrees(&output(&mut command)?))
}

fn parse_worktrees(output: &str) -> Vec<Worktree> {
    let parse = |block: &str| {
        let value = |key: &str| {
            let mut lines = block.lines();
            lines.find_map(|line| line.strip_prefix(key)?.strip_prefix(' '))
        };
        Some(Worktree {
            path: value("worktree")?.into(),
            hash: value("HEAD").unwrap_or_default().to_owned(),
            branch: value("branch").map(|name| {
                let name = name.strip_prefix("refs/heads/").unwrap_or(name);
                name.to_owned()
            }),
        })
    };
    output.split("\n\n").filter_map(parse).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotated_tags_point_to_their_commit() {
        let line = ["v1", "", " ", "", "", "ccc", "ttt", "", "Ana", "9", "First"].join("\u{1f}");
        let tag = parse_reference(RefKind::Tag, &line).unwrap();
        assert_eq!(
            (tag.commit.hash.as_str(), tag.commit.author.as_str()),
            ("ccc", "Ana")
        );
        let line = [
            "o/HEAD",
            "refs/remotes/o/main",
            "",
            "",
            "",
            "",
            "c",
            "A",
            "",
            "1",
            "x",
        ];
        assert_eq!(parse_reference(RefKind::Remote, &line.join("\u{1f}")), None);
    }

    #[test]
    fn worktrees_may_have_no_branch() {
        let output =
            "worktree /a b\nHEAD 111\nbranch refs/heads/x/y\n\nworktree /c\nHEAD 222\ndetached\n\n";
        let found = parse_worktrees(output);
        assert_eq!(found[0].path, Path::new("/a b"));
        assert_eq!(found[0].branch.as_deref(), Some("x/y"));
        assert_eq!((found[1].hash.as_str(), &found[1].branch), ("222", &None));
    }
}
