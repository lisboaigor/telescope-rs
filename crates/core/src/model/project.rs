//! The scanned project: modules, folders and files.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{
    Change, Coupling, Diff, FileId, FolderId, ImportGraph, Language, Languages, Layering, ModuleId,
};

/// Immutable snapshot of a project. A new scan creates another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Displayed name: the last segment of `root`.
    pub name: String,
    /// Root, absolute. Every other path in `Project` is relative to it.
    pub root: PathBuf,
    /// Languages that the user added, as they were when the project was read.
    pub languages: Languages,
    /// Modules, in path order.
    pub modules: Vec<Module>,
    /// Folders of all modules.
    pub folders: Vec<Folder>,
    /// Source files of all modules, in path order.
    pub files: Vec<SourceFile>,
    /// Who imports whom.
    pub imports: ImportGraph,
    /// Which layer each module is in, and the cycles between modules.
    pub layering: Layering,
    /// Files that change together, from the strongest pair to the weakest.
    pub couplings: Vec<Coupling>,
    /// Commits within the heat map window that touched its files, from the newest.
    pub history: Vec<Change>,
    /// What the current branch changes, if a base was asked for.
    pub diff: Option<Diff>,
}

/// Unit of the initial map: a crate, a package or a first-level folder. The
/// detection rules are in [`crate::scan::modules`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Module {
    /// Position in `Project::modules`.
    pub id: ModuleId,
    /// Package name in the manifest or, without a manifest, the folder name.
    pub name: String,
    /// Root folder of the module.
    pub root: FolderId,
    /// What it is, in its own words: the manifest, the `README.md` or the comments.
    pub summary: Option<String>,
    /// The file that stands for it, such as `lib.rs` or `index.ts`.
    pub main: Option<FileId>,
    /// Programs its manifest declares, wherever their files are.
    pub programs: Vec<FileId>,
    /// Public names of its main file.
    pub offers: Vec<String>,
}

/// Folder with code, directly or indirectly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    /// Position in `Project::folders`.
    pub id: FolderId,
    /// Module it belongs to.
    pub module: ModuleId,
    /// Parent folder; `None` at the module root.
    pub parent: Option<FolderId>,
    /// Path relative to the project root.
    pub path: PathBuf,
    /// Subfolders, in alphabetical order.
    pub folders: Vec<FolderId>,
    /// Direct files, in alphabetical order.
    pub files: Vec<FileId>,
}

/// Source file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    /// Position in `Project::files`.
    pub id: FileId,
    /// Folder it is in.
    pub folder: FolderId,
    /// Path relative to the project root.
    pub path: PathBuf,
    /// Language, by extension.
    pub language: Language,
    /// Commits that touched the file within the heat map window.
    pub commits: u32,
}
