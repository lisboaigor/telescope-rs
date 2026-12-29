//! The recent history, for the heat map, for what changes together and for who works where.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::git;
use crate::model::{Change, Commit, Coupling, FileId, SourceFile};

/// A commit that touches more files than this says nothing about any pair of them:
/// formatting, renames, generated code.
const LARGE_COMMIT: usize = 30;
/// Fewer commits together than this may be a coincidence.
const FEW_COMMITS: u32 = 3;
/// How many pairs are kept, from the strongest.
const MAX_PAIRS: usize = 500;

/// Commits of the last `days` days, from the newest, with the paths each one touched.
///
/// Without git, or outside a repository, returns an empty list: history is an extra
/// and never prevents the scan.
#[must_use]
pub fn commits(root: &Path, days: u32) -> Vec<(Commit, Vec<PathBuf>)> {
    let mut command = git::command(root);
    command
        .args(["log", "--name-only", "-z", "--relative"])
        // With `log.showSignature` on, git would mix signatures with the paths.
        .arg("--no-show-signature")
        .arg(format!("--format=%x01{}", git::FORMAT))
        .arg(format!("--since={days}.days"));
    match git::output(&mut command) {
        Ok(output) => split_commits(&output),
        Err(error) => {
            tracing::warn!(%error, "no commit history");
            Vec::new()
        }
    }
}

/// Each commit starts with `\x01`; its header and its paths end in NUL.
fn split_commits(output: &str) -> Vec<(Commit, Vec<PathBuf>)> {
    output
        .split('\u{1}')
        .filter_map(|text| {
            let mut parts = text.split('\0');
            let commit = git::parse_commit(parts.next()?)?;
            let paths: Vec<_> = parts
                .map(|path| path.trim_start_matches('\n'))
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .collect();
            (!paths.is_empty()).then_some((commit, paths))
        })
        .collect()
}

/// Commits that touched each path. Each commit lists a path only once.
#[must_use]
pub fn count(commits: &[(Commit, Vec<PathBuf>)]) -> HashMap<&Path, u32> {
    let mut counts = HashMap::new();
    for path in commits.iter().flat_map(|(_, paths)| paths) {
        *counts.entry(path.as_path()).or_default() += 1;
    }
    counts
}

/// The commits that touched files of the project, with the files instead of the paths.
#[must_use]
pub fn changes(files: &[SourceFile], commits: Vec<(Commit, Vec<PathBuf>)>) -> Vec<Change> {
    let ids: HashMap<&Path, FileId> = files
        .iter()
        .map(|file| (file.path.as_path(), file.id))
        .collect();
    commits
        .into_iter()
        .filter_map(|(commit, paths)| {
            let mut files: Vec<_> = paths
                .iter()
                .filter_map(|path| ids.get(path.as_path()).copied())
                .collect();
            files.sort_unstable();
            (!files.is_empty()).then_some(Change { commit, files })
        })
        .collect()
}

/// Pairs of files that changed in the same commits, from the strongest to the weakest.
#[must_use]
pub fn couplings(files: &[SourceFile], commits: &[(Commit, Vec<PathBuf>)]) -> Vec<Coupling> {
    let ids: HashMap<&Path, FileId> = files
        .iter()
        .map(|file| (file.path.as_path(), file.id))
        .collect();
    let mut pairs: BTreeMap<(FileId, FileId), u32> = BTreeMap::new();
    let small = commits
        .iter()
        .map(|(_, paths)| paths)
        .filter(|paths| paths.len() <= LARGE_COMMIT);
    for paths in small {
        let mut touched: Vec<_> = paths
            .iter()
            .filter_map(|path| ids.get(path.as_path()).copied())
            .collect();
        touched.sort_unstable();
        for (index, &a) in touched.iter().enumerate() {
            for &b in &touched[index + 1..] {
                *pairs.entry((a, b)).or_default() += 1;
            }
        }
    }
    let mut couplings: Vec<_> = pairs
        .into_iter()
        .filter(|&(_, commits)| commits >= FEW_COMMITS)
        .map(|((a, b), commits)| Coupling { a, b, commits })
        .collect();
    couplings.sort_by_key(|pair| std::cmp::Reverse(pair.commits));
    couplings.truncate(MAX_PAIRS);
    couplings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commits_are_split_by_their_mark() {
        let output = "\u{1}h1\u{1f}Ana\u{1f}20\u{1f}\u{1f}One\0\na b.rs\0c.rs\0\
            \u{1}h2\u{1f}Bia\u{1f}15\u{1f}\u{1f}Empty\0\u{1}h3\u{1f}Bia\u{1f}10\u{1f}\u{1f}Two\0\nc.rs\0";
        let commits = split_commits(output);
        let found: Vec<_> = commits
            .iter()
            .map(|(commit, paths)| (commit.author.as_str(), commit.time, paths.len()))
            .collect();
        assert_eq!(found, [("Ana", 20, 2), ("Bia", 10, 1)]);
        assert_eq!(commits[0].1[0], Path::new("a b.rs"));
        assert_eq!(count(&commits)[Path::new("c.rs")], 2);
    }
}
