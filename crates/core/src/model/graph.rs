//! Import graph and layers.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::Review;

use super::{Commit, FileId, ModuleId};

/// Imports between project files, in both directions. The vectors are indexed by
/// [`FileId`], without repetition and in ascending order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportGraph {
    /// `imports[a]` are the files `a` imports.
    pub imports: Vec<Vec<FileId>>,
    /// `importers[b]` are the files that import `b`. Mirror of `imports`.
    pub importers: Vec<Vec<FileId>>,
    /// The part of `imports[a]` that is only there because of a `mod name;`. It says where
    /// a file is, not that `a` uses anything from it.
    pub declared: Vec<Vec<FileId>>,
    /// Files that each one declares with a Rust `mod name;`: they are inside its module.
    pub children: Vec<Vec<FileId>>,
    /// Imports that did not lead to a project file (external library, dynamic path,
    /// error). Only the count per file.
    pub unresolved: Vec<u32>,
    /// Libraries from outside the project that each file imports, by name.
    pub external: Vec<Vec<String>>,
}

impl ImportGraph {
    /// The graph of `files` files before anything is read from them.
    #[must_use]
    pub fn without_imports(files: usize) -> Self {
        Self {
            imports: vec![Vec::new(); files],
            importers: vec![Vec::new(); files],
            declared: vec![Vec::new(); files],
            children: vec![Vec::new(); files],
            unresolved: vec![0; files],
            external: vec![Vec::new(); files],
        }
    }
}

/// Summed link between two modules or two folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link<T> {
    /// The other side of the link.
    pub to: T,
    /// How many (file, file) pairs make up the link.
    pub weight: u32,
}

/// Top-to-bottom order of the modules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layering {
    /// `layers[0]` is the top: modules nobody depends on.
    pub layers: Vec<Vec<ModuleId>>,
    /// Groups of modules that depend on each other. Only groups of 2 or more.
    pub cycles: Vec<Vec<ModuleId>>,
    /// Who uses whom, and with how many imports.
    pub links: Vec<ModuleLink>,
    /// Names the project gives to its layers, from the top. There may be fewer than layers.
    pub names: Vec<String>,
}

/// An edge between two modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleLink {
    /// Who imports.
    pub from: ModuleId,
    /// Who is imported.
    pub to: ModuleId,
    /// Number of imports.
    pub weight: u32,
}

/// Two files that change in the same commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coupling {
    /// The first one, in path order.
    pub a: FileId,
    /// The other one.
    pub b: FileId,
    /// Commits that touched both.
    pub commits: u32,
}

/// A recent commit and the files of the project it touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The commit.
    pub commit: Commit,
    /// Files, in path order. Never empty.
    pub files: Vec<FileId>,
}

/// What the current branch changes, compared to another one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diff {
    /// Branch, tag or commit compared to.
    pub base: String,
    /// Files that differ and are in the project, in path order.
    pub files: Vec<FileId>,
    /// Everything else that differs: deleted files, documents, settings.
    pub others: Vec<PathBuf>,
    /// What the changes do to the project.
    pub review: Review,
}
