//! A copy of the repository with a pull request checked out, outside of the explored project, so
//! that any of them can be reviewed while the project stays on its branch.
//!
//! **The only place where git writes**, and only inside of the folder given for the copy: from the
//! project it borrows the objects and reads the address of the remote.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::git;

/// Why there is no copy.
#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    /// The folder of the copy cannot be made, or git did not run.
    #[error("could not make the copy: {0}")]
    Io(#[from] io::Error),
    /// Git refused.
    #[error("could not make the copy: {0}")]
    Git(#[from] git::GitError),
}

/// Checks out the pull request `number`, which goes into the branch `base`, in a copy under
/// `cache`. There is one copy for each project, which the next pull request reuses. Returns the
/// folder that stands for `root` in the copy.
///
/// # Errors
///
/// See [`CopyError`].
pub fn checkout(root: &Path, number: u64, base: &str, cache: &Path) -> Result<PathBuf, CopyError> {
    let ask = |arguments: &[&str]| {
        let mut command = git::command(root);
        command.args(arguments);
        git::output(&mut command).map(|answer| answer.trim_end_matches('\n').to_owned())
    };
    let top = ask(&["rev-parse", "--show-toplevel"])?;
    // The part of the repository that is explored.
    let inside = ask(&["rev-parse", "--show-prefix"])?;
    let address = ask(&["remote", "get-url", "origin"])?;

    let copy = cache.join(folder_of(Path::new(&top)));
    fs::create_dir_all(cache)?;
    if !copy.join(".git").is_dir() {
        let mut clone = write(cache);
        clone.args(["clone", "--quiet", "--shared", "--no-checkout", "--", &top]);
        clone.arg(&copy);
        git::output(&mut clone)?;
    }
    let run = |arguments: &[&str]| {
        let mut command = write(&copy);
        command.args(arguments);
        git::output(&mut command)
    };
    // Cloned from the disk, it would look for the pull requests in the project.
    run(&["remote", "set-url", "origin", &address])?;
    run(&[
        "fetch",
        "--quiet",
        "--no-tags",
        "origin",
        &format!("+refs/heads/{base}:refs/remotes/origin/{base}"),
        &format!("+refs/pull/{number}/head:refs/telescope/pull"),
    ])?;
    run(&[
        "checkout",
        "--quiet",
        "--force",
        "--detach",
        "refs/telescope/pull",
        "--",
    ])?;
    run(&["clean", "--quiet", "--force", "-d"])?;
    Ok(copy.join(inside))
}

/// `git` for the copy. Hooks do not run, and it never stops to ask for a password.
fn write(folder: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .args(["-c", "core.hooksPath=/dev/null"])
        .args(["-c", "advice.detachedHead=false"])
        // The account of `gh`, if the user has no other way to sign in.
        .args(["-c", "credential.helper=!gh auth git-credential"])
        .current_dir(folder)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LFS_SKIP_SMUDGE", "1");
    command
}

/// A folder for the path of the project, as two may have the same name, and inside of it one with
/// that name, which is the one shown.
fn folder_of(top: &Path) -> PathBuf {
    let path = top.to_string_lossy();
    let hash = path.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    Path::new(&format!("{hash:x}")).join(top.file_name().unwrap_or_default())
}
