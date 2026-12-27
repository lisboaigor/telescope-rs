//! Who has been working where, from the history read with the project.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

use crate::model::{Commit, FileId, Project};

/// Recent work on some files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recent<'a> {
    /// The newest commit that touched any of them.
    pub last: Option<&'a Commit>,
    /// Authors and how many commits each one has there, from the most to the least.
    pub authors: Vec<(&'a str, usize)>,
}

/// Recent work on `files`, within the days the project was read with.
#[must_use]
pub fn recent<'a>(project: &'a Project, files: &[FileId]) -> Recent<'a> {
    let files: HashSet<_> = files.iter().collect();
    let mut authors: BTreeMap<&str, usize> = BTreeMap::new();
    let mut last = None;
    // From the newest.
    for change in &project.history {
        if change.files.iter().any(|file| files.contains(file)) {
            last = last.or(Some(&change.commit));
            *authors.entry(&change.commit.author).or_default() += 1;
        }
    }
    let mut authors: Vec<_> = authors.into_iter().collect();
    authors.sort_by_key(|&(_, commits)| Reverse(commits));
    Recent { last, authors }
}
