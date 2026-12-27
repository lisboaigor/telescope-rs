//! What the user already read of the changes, kept across sessions in the user's own settings
//! folder: nothing is ever written to the explored project.
//!
//! What is kept are stamps of **stretches** of change, so that what was read stays read while the
//! rest of its file changes.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;
use telescope_rs_core::model::Review;

use crate::settings;

/// What was read of each file, relative to the root: stamps of stretches, or of the whole file.
pub type Seen = BTreeMap<PathBuf, BTreeSet<u64>>;

/// What was read, by the root of each project.
pub type Reviewed = BTreeMap<PathBuf, Seen>;

/// How many stretches of a file were read, and how many it has.
#[must_use]
pub fn parts_read(seen: &Seen, review: &Review, path: &Path) -> (usize, usize) {
    let parts = review.parts.get(path).map_or(&[][..], Vec::as_slice);
    let read = seen.get(path);
    let done = parts
        .iter()
        .filter(|&stamp| read.is_some_and(|read| read.contains(stamp)));
    (done.count(), parts.len())
}

/// Whether nothing of the file is left to read. `file` is the stamp of its whole content.
#[must_use]
pub fn is_read(seen: &Seen, review: &Review, path: &Path, file: u64) -> bool {
    let (done, all) = parts_read(seen, review, path);
    seen.get(path).is_some_and(|read| read.contains(&file)) || all > 0 && done == all
}

/// `reviewed.json`, in the [settings folder](settings::folder).
#[must_use]
pub fn default_file() -> Option<PathBuf> {
    Some(settings::folder()?.join("reviewed.json"))
}

/// Reads what was seen. Without the file, nothing was.
///
/// # Errors
///
/// If the file exists and cannot be understood.
pub fn load(file: &Path) -> io::Result<Reviewed> {
    match std::fs::read(file) {
        Ok(bytes) => {
            type Kept = BTreeMap<PathBuf, BTreeMap<PathBuf, Value>>;
            let kept: Kept = serde_json::from_slice(&bytes)?;
            // The files of before kept one stamp, of the whole file.
            let stamps = |kept: Value| match kept.as_u64() {
                Some(stamp) => Ok(BTreeSet::from([stamp])),
                None => serde_json::from_value(kept),
            };
            let mut reviewed = Reviewed::new();
            for (root, files) in kept {
                let seen = files
                    .into_iter()
                    .map(|(path, kept)| Ok((path, stamps(kept)?)))
                    .collect::<serde_json::Result<Seen>>()?;
                reviewed.insert(root, seen);
            }
            Ok(reviewed)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Reviewed::new()),
        Err(error) => Err(error),
    }
}

/// Replaces what was seen of one project, keeping the others.
///
/// # Errors
///
/// If the file cannot be read or written. A file that cannot be understood is not
/// overwritten.
pub fn save(file: &Path, root: &Path, seen: &Seen) -> io::Result<()> {
    let mut reviewed = load(file)?;
    if seen.is_empty() {
        reviewed.remove(root);
    } else {
        reviewed.insert(root.to_path_buf(), seen.clone());
    }
    settings::replace(file, &serde_json::to_vec_pretty(&reviewed)?)
}
