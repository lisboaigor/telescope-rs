//! What differs between where the current branch left another one and the disk.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::disk::reading_disk;
use super::{GitError, Patch, PatchKind, PatchLine, command, output, parse_diff, patch_options};

/// Changes since a commit, with what is not committed.
#[derive(Debug, Clone)]
pub struct Since {
    /// Commit where the current branch left the base.
    pub commit: String,
    /// Files that did not exist there, also the ones git does not know.
    pub added: BTreeSet<PathBuf>,
    /// Files that differ.
    pub modified: BTreeSet<PathBuf>,
    /// Files that are gone.
    pub deleted: BTreeSet<PathBuf>,
    /// Of all those, the ones that are not committed.
    pub uncommitted: BTreeSet<PathBuf>,
    /// The changes, with the whole text of the files git does not know.
    pub patch: Patch,
}

/// Compares the disk with where the current branch left `base`. Paths are relative to `root`.
///
/// # Errors
///
/// See [`GitError`].
pub fn since(root: &Path, base: &str) -> Result<Since, GitError> {
    let mut merge = command(root);
    merge.args(["merge-base", "--end-of-options", base, "HEAD"]);
    let commit = output(&mut merge)?.trim().to_owned();

    let mut list = reading_disk(root);
    list.args(["diff", "--name-status", "--no-renames", "--relative", "-z"]);
    list.args([&commit, "--"]);
    let list = output(&mut list)?;
    let (mut added, mut modified, mut deleted) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut fields = list.split('\0').filter(|field| !field.is_empty());
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        match status {
            "A" => added.insert(PathBuf::from(path)),
            "D" => deleted.insert(PathBuf::from(path)),
            _ => modified.insert(PathBuf::from(path)),
        };
    }

    let mut unknown = command(root);
    unknown.args(["ls-files", "--others", "--exclude-standard", "-z"]);
    let unknown = output(&mut unknown)?;
    let unknown = unknown.split('\0').filter(|path| !path.is_empty());
    let unknown: Vec<PathBuf> = unknown.map(PathBuf::from).collect();
    added.extend(unknown.iter().cloned());

    let mut dirty = reading_disk(root);
    dirty.args([
        "diff",
        "--name-only",
        "--no-renames",
        "--relative",
        "-z",
        "HEAD",
        "--",
    ]);
    let dirty = output(&mut dirty)?;
    let dirty = dirty.split('\0').filter(|path| !path.is_empty());
    let uncommitted = dirty.map(PathBuf::from).chain(unknown.iter().cloned());

    let mut diff = reading_disk(root);
    diff.arg("diff").args(patch_options()).arg("--no-renames");
    diff.args([&commit, "--"]);
    // All of it: what is analyzed cannot miss the end. The dialog cuts what it shows.
    let (mut lines, mut is_cut) = parse_diff(&output(&mut diff)?, usize::MAX);
    for path in &unknown {
        is_cut |= !append(root, path, &mut lines, usize::MAX);
    }

    Ok(Since {
        commit,
        added,
        modified,
        deleted,
        uncommitted: uncommitted.collect(),
        patch: Patch {
            commit: None,
            body: String::new(),
            lines,
            is_cut,
        },
    })
}

/// The whole of a file, relative to `root`, with what changed in it since `commit`.
///
/// # Errors
///
/// See [`GitError`].
pub fn whole(root: &Path, commit: &str, path: &Path) -> Result<Patch, GitError> {
    let mut diff = reading_disk(root);
    diff.arg("diff").args(patch_options()).arg("--no-renames");
    diff.args(["--unified=1000000", commit, "--"]).arg(path);
    let (mut lines, mut is_cut) = parse_diff(&output(&mut diff)?, usize::MAX);
    // One git does not know has no diff: it is all new.
    if lines.is_empty() {
        is_cut = !append(root, path, &mut lines, usize::MAX);
    }
    Ok(Patch {
        commit: None,
        body: String::new(),
        lines,
        is_cut,
    })
}

/// A file git does not know, all of it as new. `false` if it did not fit.
fn append(root: &Path, path: &Path, lines: &mut Vec<PatchLine>, most: usize) -> bool {
    let row = |kind, text: &str, number| PatchLine {
        kind,
        text: text.to_owned(),
        number,
    };
    lines.push(row(PatchKind::File, &path.to_string_lossy(), None));
    lines.push(row(PatchKind::Note, "new file, not tracked", None));
    let bytes = std::fs::read(root.join(path)).unwrap_or_default();
    if bytes.contains(&0) {
        return true;
    }
    for (text, number) in String::from_utf8_lossy(&bytes).lines().zip(1..) {
        if lines.len() >= most {
            return false;
        }
        lines.push(row(PatchKind::Added, text, Some(number)));
    }
    true
}

/// A file, relative to `root`, as it was at a commit.
///
/// # Errors
///
/// See [`GitError`].
pub fn text_at(root: &Path, commit: &str, path: &Path) -> Result<String, GitError> {
    let mut command = command(root);
    command
        .args(["cat-file", "blob", "--end-of-options"])
        .arg(format!("{commit}:./{}", path.display()));
    output(&mut command)
}

/// The commit checked out, and the name of the branch.
///
/// # Errors
///
/// See [`GitError`].
pub fn head(root: &Path) -> Result<(String, String), GitError> {
    let mut hash = command(root);
    hash.args(["rev-parse", "HEAD"]);
    let mut name = command(root);
    name.args(["rev-parse", "--abbrev-ref", "HEAD"]);
    Ok((
        output(&mut hash)?.trim().to_owned(),
        output(&mut name)?.trim().to_owned(),
    ))
}

/// Whether the current branch has `commit`.
#[must_use]
pub fn is_in_head(root: &Path, commit: &str) -> bool {
    let mut command = command(root);
    command.args([
        "merge-base",
        "--is-ancestor",
        "--end-of-options",
        commit,
        "HEAD",
    ]);
    output(&mut command).is_ok()
}

/// Whether git knows a commit by this name.
#[must_use]
pub fn resolve(root: &Path, name: &str) -> bool {
    let mut command = command(root);
    command.args(["rev-parse", "--verify", "--quiet", "--end-of-options"]);
    command.arg(format!("{name}^{{commit}}"));
    output(&mut command).is_ok()
}

/// The files of a commit inside of `root`, relative to it.
///
/// # Errors
///
/// See [`GitError`].
pub fn files_at(root: &Path, commit: &str) -> Result<Vec<PathBuf>, GitError> {
    let mut command = command(root);
    command.args(["ls-tree", "-r", "-z", "--name-only", commit]);
    let found = output(&mut command)?;
    let paths = found.split('\0').filter(|path| !path.is_empty());
    Ok(paths.map(PathBuf::from).collect())
}

/// Every line of some files of a commit, with its file. One `git` reads many of them: starting
/// one for each file, or searching in all the files, takes seconds in a large project.
///
/// # Errors
///
/// See [`GitError`].
pub fn lines_of(
    root: &Path,
    commit: &str,
    paths: &[PathBuf],
) -> Result<Vec<(PathBuf, String)>, GitError> {
    let mut lines = Vec::new();
    // A command line has a limit, and on Windows it is short.
    for paths in paths.chunks(100) {
        let mut command = command(root);
        command.args(["grep", "-I", "-z", "--no-color", "-e", "", commit, "--"]);
        let found = output(command.args(paths))?;
        lines.extend(found.lines().filter_map(|line| {
            let (place, line) = line.split_once('\0')?;
            let (_, path) = place.split_once(':')?;
            Some((PathBuf::from(path), line.to_owned()))
        }));
    }
    Ok(lines)
}

/// The branch that the current one most likely left: of the usual ones, the one with the fewest
/// commits since. `None` if there is none besides the current one.
#[must_use]
pub fn nearest_base(root: &Path) -> Option<String> {
    let (_, current) = head(root).ok()?;
    let mut default = command(root);
    default.args([
        "symbolic-ref",
        "--quiet",
        "--short",
        "refs/remotes/origin/HEAD",
    ]);
    let default = output(&mut default).ok();
    let usual = [
        "origin/main",
        "origin/master",
        "origin/develop",
        "main",
        "master",
        "develop",
    ];
    let names = default.iter().map(|name| name.trim()).chain(usual);
    names
        .filter(|&name| name != current && resolve(root, name))
        .filter_map(|name| {
            let mut count = command(root);
            count.args(["rev-list", "--count", "--end-of-options"]);
            count.arg(format!("{name}..HEAD"));
            let count: u32 = output(&mut count).ok()?.trim().parse().ok()?;
            Some((count, name))
        })
        // The first of the ones that are as near.
        .min_by_key(|&(count, _)| count)
        .map(|(_, name)| name.to_owned())
}
