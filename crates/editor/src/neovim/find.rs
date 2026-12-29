//! Looks for a running Neovim on the project, when nothing says which one.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The sockets that Neovim makes by itself are in `folder` or up to two folders inside of it:
/// `$XDG_RUNTIME_DIR/nvim.<pid>.0`, or `$TMPDIR/nvim.<user>/<random>/nvim.<pid>.0`.
///
/// Of those on the project at `root`, the one with a file of it open, and then the newest.
#[must_use]
pub fn find(folder: &Path, root: &Path) -> Option<PathBuf> {
    let mut sockets = Vec::new();
    collect(folder, 2, &mut sockets);
    sockets
        .into_iter()
        .filter_map(|(made, socket)| {
            let holds = super::holds(&socket, root).ok()?;
            (holds > 0).then_some((holds, made, socket))
        })
        .max_by_key(|(holds, made, _)| (*holds, *made))
        .map(|(_, _, socket)| socket)
}

fn collect(folder: &Path, depth: u8, sockets: &mut Vec<(SystemTime, PathBuf)>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        // Only what Neovim names: the rest of the temporary folder is of others.
        if !entry.file_name().to_string_lossy().starts_with("nvim") {
            continue;
        }
        let Ok(data) = entry.metadata() else {
            continue;
        };
        if data.is_dir() {
            if depth > 0 {
                collect_all(&entry.path(), depth - 1, sockets);
            }
        } else if is_socket(&data) {
            let made = data.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            sockets.push((made, entry.path()));
        }
    }
}

/// Inside of a folder of Neovim, the folders have any name.
fn collect_all(folder: &Path, depth: u8, sockets: &mut Vec<(SystemTime, PathBuf)>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(data) = entry.metadata() else {
            continue;
        };
        if data.is_dir() && depth > 0 {
            collect_all(&entry.path(), depth - 1, sockets);
        } else if is_socket(&data) && entry.file_name().to_string_lossy().starts_with("nvim") {
            let made = data.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            sockets.push((made, entry.path()));
        }
    }
}

#[cfg(unix)]
fn is_socket(data: &fs::Metadata) -> bool {
    std::os::unix::fs::FileTypeExt::is_socket(&data.file_type())
}

/// On Windows the servers are named pipes, which are not in a folder.
#[cfg(not(unix))]
fn is_socket(_: &fs::Metadata) -> bool {
    false
}
