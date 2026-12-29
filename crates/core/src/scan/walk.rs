//! Finds the source files, respecting `.gitignore`.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use ignore::{DirEntry, WalkBuilder};

use super::ScanError;
use crate::model::{Language, Languages};

/// Source files under `root`, with relative paths, in alphabetical order. Uses
/// `ignore::WalkBuilder`; does not follow symbolic links.
///
/// `.gitignore` applies even outside a git repository, and the folders where tools keep the
/// libraries are always left out: they are never project code. A path that is not UTF-8 is skipped
/// with a warning, because it would not fit in a serialized event.
///
/// # Errors
///
/// [`ScanError::NotADirectory`], [`ScanError::NoSources`] or [`ScanError::Io`].
pub fn source_files(
    root: &Path,
    languages: &Languages,
) -> Result<Vec<(PathBuf, Language)>, ScanError> {
    // `WalkBuilder` accepts a file as the root and only fails while reading;
    // opening the folder first separates root errors from errors in one entry.
    std::fs::read_dir(root).map_err(|source| root_error(root, source))?;

    let mut files: Vec<_> = WalkBuilder::new(root)
        .require_git(false)
        .filter_entry(|entry| !is_of_others(entry))
        .build()
        .filter_map(|entry| {
            entry
                .inspect_err(|error| tracing::warn!(%error, "entry skipped during the scan"))
                .ok()
        })
        .filter_map(|entry| source_file(root, languages, &entry))
        .collect();

    if files.is_empty() {
        return Err(ScanError::NoSources(root.to_path_buf()));
    }
    files.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
    Ok(files)
}

/// Classifies an error opening the root.
pub(super) fn root_error(root: &Path, source: std::io::Error) -> ScanError {
    match source.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => {
            ScanError::NotADirectory(root.to_path_buf())
        }
        _ => ScanError::Io {
            path: root.to_path_buf(),
            source,
        },
    }
}

fn source_file(
    root: &Path,
    languages: &Languages,
    entry: &DirEntry,
) -> Option<(PathBuf, Language)> {
    if !entry.file_type()?.is_file() {
        return None;
    }
    let language = languages.of(entry.path())?;
    let path = entry.path().strip_prefix(root).ok()?;
    let Some(text) = path.to_str() else {
        tracing::warn!(path = %path.display(), "path is not UTF-8; file skipped");
        return None;
    };
    if language == Language::Unknown && !is_text(entry.path()) {
        return None;
    }
    // With `/` on every system: it is what is shown, and what `git` takes.
    let path = PathBuf::from(text.replace(std::path::MAIN_SEPARATOR, "/"));
    Some((path, language))
}

/// Whether it is a folder with libraries.
fn is_of_others(entry: &DirEntry) -> bool {
    let is_folder = entry.file_type().is_some_and(|kind| kind.is_dir());
    // The one that was asked for is explored, whatever its name.
    if !is_folder || entry.depth() == 0 {
        return false;
    }
    let has = |name: &str| entry.path().join(name).exists();
    match entry.file_name().to_str() {
        Some("node_modules" | "bower_components" | "__pycache__" | "site-packages") => true,
        // Go and PHP.
        Some("vendor") => has("modules.txt") || has("autoload.php"),
        Some("Pods") => has("Manifest.lock"),
        // Environments of Python.
        _ => has("pyvenv.cfg"),
    }
}

/// Whether the beginning of the file is text: with an unknown extension it may be anything.
fn is_text(path: &Path) -> bool {
    let mut start = [0; 1024];
    let read = File::open(path).and_then(|mut file| file.read(&mut start));
    read.is_ok_and(|length| !start[..length].contains(&0))
}
