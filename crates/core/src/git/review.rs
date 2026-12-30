//! What differs between where the current branch left another one and the disk.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use super::disk::reading_disk;
use super::link::remote;
use super::log::first_line;
use super::{GitError, Patch, PatchKind, PatchLine, command, output, parse_diff, patch_options};

/// How long to wait for the remote.
const PATIENCE: Duration = Duration::from_secs(5);

/// Changes since a commit, with what is not committed.
#[derive(Debug, Clone)]
pub struct Since {
    /// Commit where the current branch left the base.
    pub commit: String,
    /// Files that did not exist there, also the ones git does not know.
    pub added: BTreeSet<PathBuf>,
    /// Where each file that moved was, by where it is now. The first is also in `deleted`, and the
    /// second in `added`; the patch only has what changed on the way.
    pub moved: BTreeMap<PathBuf, PathBuf>,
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
    // `--raw` also has files where only the date changed, which `--numstat` leaves out: asking git
    // to look better would make it write to the index.
    list.args(["diff", "--raw", "--numstat", "--no-renames", "--relative"]);
    list.arg(ANY_LINE_BREAK);
    list.args(["-z", &commit, "--"]);
    let list = output(&mut list)?;
    let mut statuses = Vec::new();
    let mut changed = BTreeSet::new();
    let mut fields = list.split('\0').filter(|field| !field.is_empty());
    while let Some(field) = fields.next() {
        if field.starts_with(':') {
            let status = field.chars().last();
            statuses.extend(status.zip(fields.next()));
        } else {
            changed.extend(counted(field));
        }
    }
    let (mut added, mut modified, mut deleted) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for (status, path) in statuses {
        let path = PathBuf::from(path);
        match status {
            'A' => added.insert(path),
            'D' => deleted.insert(path),
            _ if changed.contains(&path) => modified.insert(path),
            _ => false,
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
        "--numstat",
        "--no-renames",
        "--relative",
        ANY_LINE_BREAK,
        "-z",
        "HEAD",
        "--",
    ]);
    let dirty = output(&mut dirty)?;
    let dirty = dirty.split('\0').filter(|path| !path.is_empty());
    let uncommitted = dirty.filter_map(counted).chain(unknown.iter().cloned());

    let mut diff = reading_disk(root);
    diff.arg("diff")
        .args(patch_options())
        .args([RENAMES, ANY_LINE_BREAK]);
    diff.args([&commit, "--"]);
    // All of it: what is analyzed cannot miss the end. The dialog cuts what it shows.
    let (mut lines, mut is_cut) = parse_diff(&output(&mut diff)?, usize::MAX);
    for path in &unknown {
        is_cut |= !append(root, path, &mut lines, usize::MAX);
    }

    let moved = moved(root, &commit)?;

    Ok(Since {
        commit,
        added,
        moved,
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

/// Said every time: the configuration of the user may turn it off.
const RENAMES: &str = "--find-renames";

/// On Windows, `core.autocrlf` compares the disk without `\r` with commits that may have it: every
/// line of the file would look new.
const ANY_LINE_BREAK: &str = "--ignore-cr-at-eol";

/// See [`Since::moved`].
fn moved(root: &Path, commit: &str) -> Result<BTreeMap<PathBuf, PathBuf>, GitError> {
    let mut list = reading_disk(root);
    list.args(["diff", "--name-status", "--diff-filter=R", RENAMES]);
    list.args(["--relative", "-z", commit, "--"]);
    let list = output(&mut list)?;
    let mut fields = list.split('\0').filter(|field| !field.is_empty());
    let mut moved = BTreeMap::new();
    // How much is the same, where it was and where it is.
    while let (Some(_), Some(from), Some(to)) = (fields.next(), fields.next(), fields.next()) {
        moved.insert(PathBuf::from(to), PathBuf::from(from));
    }
    Ok(moved)
}

/// The path of a row of `--numstat`: `added`, `removed` and `path`, with tabs between them.
fn counted(row: &str) -> Option<PathBuf> {
    row.splitn(3, '\t').nth(2).map(PathBuf::from)
}

/// The whole of a file, relative to `root`, with what changed in it since `commit`.
///
/// # Errors
///
/// See [`GitError`].
pub fn whole(root: &Path, commit: &str, path: &Path) -> Result<Patch, GitError> {
    let read = |from: Option<&Path>| {
        let mut diff = reading_disk(root);
        diff.arg("diff").args(patch_options());
        diff.args([RENAMES, ANY_LINE_BREAK]);
        diff.args(["--unified=1000000", commit, "--"]);
        diff.args(from).arg(path);
        Ok::<_, GitError>(parse_diff(&output(&mut diff)?, usize::MAX))
    };
    let (mut lines, mut is_cut) = read(None)?;
    // Alone, one that moved looks new. Finding where it was takes longer, so only then.
    let is_new =
        |line: &PatchLine| line.kind == PatchKind::Note && line.text.starts_with("new file mode");
    if lines.iter().any(is_new)
        && let Some(from) = moved(root, commit)?.get(path)
    {
        (lines, is_cut) = read(Some(from))?;
    }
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

/// The default branch of the repository, as its remote says. Without a remote, the one that `git`
/// is set to start repositories with. `None` if there is none, or it is the current one.
///
/// No name is assumed: each team has its own.
#[must_use]
pub fn default_branch(root: &Path) -> Option<String> {
    let (_, current) = head(root).ok()?;
    let exists = |name: &String| resolve(root, name);
    let found = match remote(root) {
        Some(remote) => cloned_default(root, &remote)
            .filter(exists)
            .or_else(|| asked_default(root, &remote).filter(exists)),
        None => first_line(command(root).args(["var", "GIT_DEFAULT_BRANCH"]))
            .ok()
            .filter(exists),
    };
    found.filter(|name| *name != current)
}

/// What `git clone` wrote down about the remote.
fn cloned_default(root: &Path, remote: &str) -> Option<String> {
    let head = format!("refs/remotes/{remote}/HEAD");
    first_line(command(root).args(["symbolic-ref", "--quiet", "--short", &head])).ok()
}

/// Asks the remote, for who did not get it by `git clone`. It gives up instead of asking for a
/// password or of waiting for a network that does not answer.
fn asked_default(root: &Path, remote: &str) -> Option<String> {
    let mut asking = command(root)
        .args(["ls-remote", "--symref", "--", remote, "HEAD"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "false")
        .env("SSH_ASKPASS", "false")
        .env("SSH_ASKPASS_REQUIRE", "force")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    // The answer is two short lines: it fits in the pipe without being read.
    while asking.try_wait().ok()?.is_none() {
        if start.elapsed() > PATIENCE {
            let _ = asking.kill();
            let _ = asking.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let answer = asking.wait_with_output().ok()?;
    let answer = String::from_utf8_lossy(&answer.stdout);
    let name = answer.lines().find_map(|line| {
        let name = line.strip_prefix("ref: refs/heads/")?;
        name.strip_suffix("\tHEAD")
    })?;
    Some(format!("{remote}/{name}"))
}
