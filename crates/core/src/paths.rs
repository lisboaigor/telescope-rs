//! Paths as the program keeps and shows them: the same on every system.

use std::io;
use std::path::{Component, Path, PathBuf};

/// What Windows puts before the full path of a file, once resolved.
const VERBATIM: &str = r"\\?\";

/// The full path of `path`, without links.
///
/// # Errors
///
/// If there is no such file.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    Ok(plain(path.canonicalize()?))
}

/// Without the prefix of Windows: a path with it takes no `/`, what is joined to it changes its
/// separators, and `git` does not understand it. A share of the network keeps it.
fn plain(path: PathBuf) -> PathBuf {
    let rest = path.to_str().and_then(|text| text.strip_prefix(VERBATIM));
    match rest {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// The names of `path` with `/` between them.
#[must_use]
pub fn slashed(path: &Path) -> String {
    let names: Vec<_> = path
        .components()
        .filter(|part| !matches!(part, Component::CurDir))
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    names.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_kept_without_the_prefix_and_shown_with_slashes() {
        assert_eq!(plain(r"\\?\C:\code".into()), Path::new(r"C:\code"));
        let share = r"\\?\UNC\server\code";
        assert_eq!(plain(share.into()), Path::new(share));
        assert_eq!(slashed(&Path::new("src").join("a.rs")), "src/a.rs");
    }
}
