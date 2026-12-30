//! What the current branch changes, compared to another one, with what is not committed.

use std::path::{Path, PathBuf};

use crate::imports::Reading;
use crate::model::{Diff, Project};
use crate::review::pull::{self, PullError};
use crate::review::{self, Changes};
use crate::{git, query};

/// What to compare with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Against {
    /// The branch that the current one left, found by itself, or the last commit. Without any
    /// change there is nothing to say.
    Work,
    /// A branch, tag or commit.
    Base(String),
    /// The base of a pull request of GitHub: of this number, or of the current branch.
    Pull(Option<u64>),
}

/// Why the branches cannot be compared.
#[derive(Debug, thiserror::Error)]
pub enum DiffError {
    /// Git refused, usually because the base does not exist.
    #[error("could not compare with {base}: {source}")]
    Git {
        /// Branch, tag or commit asked for.
        base: String,
        /// What git said.
        source: git::GitError,
    },
    /// The pull request cannot be read.
    #[error(transparent)]
    Pull(#[from] PullError),
}

/// Compares the project with what was asked for. `readings` is what
/// [`scan_in_steps`](super::scan_in_steps) read of each file, which is not read again. `None` if
/// nothing was asked for by name and nothing changed.
///
/// # Errors
///
/// See [`DiffError`].
pub fn compare_read(
    project: &Project,
    readings: &[Reading],
    against: &Against,
) -> Result<Option<Diff>, DiffError> {
    let number = match against {
        Against::Work => return work(project, readings),
        Against::Base(base) => return since_read(project, readings, base).map(Some),
        Against::Pull(number) => *number,
    };
    let root = &project.root;
    let found = pull::read(root, number)?;
    let checked_out = git::head(root).is_ok_and(|(_, branch)| branch == found.branch)
        || git::is_in_head(root, &found.head);
    if !checked_out {
        return Err(PullError::NotCheckedOut(found.pull.number).into());
    }
    // The branch of the server is closer to the pull request than the local one.
    let remote = format!("origin/{}", found.base);
    let base = if git::resolve(root, &remote) {
        remote
    } else {
        found.base
    };
    let mut diff = since_read(project, readings, &base)?;
    diff.review.pull = Some(found.pull);
    Ok(Some(diff))
}

/// What is being worked on. Out of a repository there is nothing to compare.
fn work(project: &Project, readings: &[Reading]) -> Result<Option<Diff>, DiffError> {
    if !git::resolve(&project.root, "HEAD") {
        return Ok(None);
    }
    let base = git::default_branch(&project.root).unwrap_or_else(|| "HEAD".to_owned());
    let diff = since_read(project, readings, &base)?;
    let is_empty = diff.files.is_empty() && diff.others.is_empty();
    Ok((!is_empty).then_some(diff))
}

/// Files that differ from where the current branch left `base`, also what is not committed.
///
/// # Errors
///
/// See [`DiffError`].
pub fn since(project: &Project, base: &str) -> Result<Diff, DiffError> {
    since_read(project, &[], base)
}

fn since_read(project: &Project, readings: &[Reading], base: &str) -> Result<Diff, DiffError> {
    let found = git::since(&project.root, base).map_err(|source| DiffError::Git {
        base: base.to_owned(),
        source,
    })?;
    let changes = Changes {
        new_lines: new_lines(&found.patch),
        lines: found.patch.lines,
        added: found.added,
        moved: found.moved,
        modified: found.modified,
        deleted: found.deleted,
        uncommitted: found.uncommitted,
    };
    let (mut files, mut others) = (Vec::new(), Vec::new());
    let paths = changes.added.iter().chain(&changes.modified);
    // One that moved is told once, where it is now.
    let deleted = changes.deleted.iter();
    let deleted = deleted.filter(|path| !changes.has_moved(path));
    for path in paths.chain(deleted) {
        match query::file_at(project, Path::new(path)) {
            Some(file) => files.push(file),
            None => others.push(PathBuf::from(path)),
        }
    }
    files.sort_unstable();
    others.sort_unstable();
    let review = review::analyze(project, readings, &found.commit, &changes, &files);
    Ok(Diff {
        base: base.to_owned(),
        files,
        others,
        review,
    })
}

/// The numbers of the added lines of each file.
fn new_lines(patch: &git::Patch) -> Vec<(PathBuf, std::collections::BTreeSet<u32>)> {
    let mut files: Vec<(PathBuf, std::collections::BTreeSet<u32>)> = Vec::new();
    for line in &patch.lines {
        match (line.kind, line.number, files.last_mut()) {
            (git::PatchKind::File, ..) => {
                files.push((line.text.clone().into(), Default::default()))
            }
            (git::PatchKind::Added, Some(number), Some((_, lines))) => {
                lines.insert(number);
            }
            _ => {}
        }
    }
    files
}
