//! The places the user marked, kept across sessions in the user's own settings folder:
//! nothing is ever written to the explored project.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::settings;

/// Marked files, relative to the root, by the root of the project.
pub type Trails = BTreeMap<PathBuf, Vec<PathBuf>>;

/// `trail.json`, in the [settings folder](settings::folder).
#[must_use]
pub fn default_file() -> Option<PathBuf> {
    Some(settings::folder()?.join("trail.json"))
}

/// Reads the marks. Without the file there are none.
///
/// # Errors
///
/// If the file exists and cannot be understood.
pub fn load(file: &Path) -> io::Result<Trails> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Trails::new()),
        Err(error) => Err(error),
    }
}

/// Replaces the marks of one project, keeping those of the others.
///
/// # Errors
///
/// If the file cannot be read or written. A file that cannot be understood is not
/// overwritten.
pub fn save(file: &Path, root: &Path, marks: &[PathBuf]) -> io::Result<()> {
    let mut trails = load(file)?;
    if marks.is_empty() {
        trails.remove(root);
    } else {
        trails.insert(root.to_path_buf(), marks.to_vec());
    }
    settings::replace(file, &serde_json::to_vec_pretty(&trails)?)
}
