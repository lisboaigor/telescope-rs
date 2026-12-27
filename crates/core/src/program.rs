//! Programs of the system, as `git` or a language server.
//!
//! On Windows many of them are scripts, as `code.cmd` and the servers installed by npm, and a
//! [`Command`] by the name alone only finds an `.exe`. They are looked for in the folders of
//! `PATH`, and never in the current one: an explored project must not say what runs.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What a program may end in on Windows, the first one first.
const ENDINGS: [&str; 3] = ["exe", "cmd", "bat"];

/// A command that runs `name`. If it is not found, running it says so.
#[must_use]
pub fn command(name: &str) -> Command {
    let found = std::env::var_os("PATH")
        .filter(|_| cfg!(windows))
        .and_then(|path| find(name, &path));
    match found {
        Some(path) => Command::new(path),
        None => Command::new(name),
    }
}

/// The file of `name` in the folders of `path`. `None` for a name that already says where it is,
/// or what it ends in.
fn find(name: &str, path: &OsStr) -> Option<PathBuf> {
    let asked = Path::new(name);
    if asked.components().count() != 1 || asked.extension().is_some() {
        return None;
    }
    // A folder that is not absolute depends on where the program is run.
    std::env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .flat_map(|folder| ENDINGS.map(|ending| folder.join(name).with_extension(ending)))
        .find(|file| file.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_found_in_the_path_and_never_beside_the_project() {
        let folder = std::env::temp_dir().join(format!("telescope-rs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("server.cmd"), "").unwrap();
        let path = std::env::join_paths([Path::new("."), &folder]).unwrap();

        assert_eq!(find("server", &path), Some(folder.join("server.cmd")));
        assert_eq!(find("server.cmd", &path), None);
        assert_eq!(find("missing", &path), None);
        assert_eq!(find("server", OsStr::new(".")), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
