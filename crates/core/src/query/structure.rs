//! What is directly inside a folder.

use crate::model::{FileId, FolderId, Project};

/// Something directly inside a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// Subfolder, with everything below it.
    Folder(FolderId),
    /// File.
    File(FileId),
}

/// Subfolders and then files of a folder.
#[must_use]
pub fn parts(project: &Project, folder: FolderId) -> Vec<Part> {
    let data = &project.folders[folder.0 as usize];
    let folders = data.folders.iter().copied().map(Part::Folder);
    folders
        .chain(data.files.iter().copied().map(Part::File))
        .collect()
}
