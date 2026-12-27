//! Reads the disk and git and builds the [`Project`](crate::model::Project).

use std::path::{Path, PathBuf};
use std::thread;

use crate::imports::Reading;
use crate::model::{ImportGraph, Languages, Layering, Project};
use crate::rules::{self, RulesError};
use crate::{imports, layers, query};

pub mod card;
pub mod churn;
pub mod diff;
pub mod modules;
pub mod walk;

/// Failure that prevents the scan. A problem with **one** file does not belong
/// here: it becomes a `tracing::warn!` and the scan goes on.
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    /// The root does not exist or is not a folder.
    #[error("{0} is not a folder")]
    NotADirectory(PathBuf),
    /// No file with code.
    #[error("no source code in {0}")]
    NoSources(PathBuf),
    /// Error reading the root.
    #[error("could not read {path}")]
    Io {
        /// Path being read.
        path: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
}

/// Scans `root` and returns the whole project: files, modules, imports and
/// layers. Does not use LSP. `progress` receives how many files were read so far.
///
/// # Errors
///
/// See [`ScanError`].
pub fn scan(
    root: &Path,
    churn_days: u32,
    languages: &Languages,
    progress: impl Fn(usize) + Sync,
) -> Result<Project, ScanError> {
    scan_in_steps(root, churn_days, languages, progress, |_| {}).map(|(project, _)| project)
}

/// The same, handing to `found` a draft of the project as soon as its files and modules are
/// known, before the content of the files is read: it has no imports, no history and no
/// descriptions. The ids of its files, folders and modules are the ones of the whole project.
///
/// # Errors
///
/// See [`ScanError`].
///
/// With the project comes what each of its files imports, in the order of the files: comparing
/// with another version only has to read what changed.
pub fn scan_in_steps(
    root: &Path,
    churn_days: u32,
    languages: &Languages,
    progress: impl Fn(usize) + Sync,
    found: impl FnOnce(Project),
) -> Result<(Project, Vec<Reading>), ScanError> {
    let root = root
        .canonicalize()
        .map_err(|source| walk::root_error(root, source))?;
    let paths = walk::source_files(&root, languages)?;
    let (modules, folders, mut files) = modules::group(&root, languages, &paths);
    found(assemble(Project {
        name: folder_name(&root),
        root: root.clone(),
        languages: languages.clone(),
        modules: modules.clone(),
        folders: folders.clone(),
        files: files.clone(),
        imports: ImportGraph::without_imports(files.len()),
        layering: Layering::default(),
        couplings: Vec::new(),
        history: Vec::new(),
        diff: None,
    }));

    let (raw, commits) = thread::scope(|scope| {
        let commits = scope.spawn(|| churn::commits(&root, churn_days));
        let raw = imports::extract_all(&root, languages, &files, progress);
        (raw, commits.join().unwrap_or_default())
    });
    let counts = churn::count(&commits);
    for file in &mut files {
        file.commits = counts.get(file.path.as_path()).copied().unwrap_or_default();
    }

    let couplings = churn::couplings(&files, &commits);
    let history = churn::changes(&files, commits);
    let modules = imports::map_in_parallel(&modules, |module| {
        card::describe(&root, languages, module.clone(), &folders, &files)
    });
    let imports = imports::build_graph(&root, languages, &files, &raw);
    let project = Project {
        name: folder_name(&root),
        root,
        languages: languages.clone(),
        modules,
        folders,
        files,
        imports,
        layering: Layering::default(),
        couplings,
        history,
        diff: None,
    };
    Ok((assemble(project), raw))
}

/// Puts the modules of the project in layers, with their names.
fn assemble(project: Project) -> Project {
    let (uses, weights) = query::module_uses(&project);
    let mut layering = layers::layering(&uses, &weights);
    // Without rules, or with ones that `check` refuses, the layers only have numbers.
    match rules::read(&project.root) {
        Ok(rules) => layering.names = rules.layers,
        Err(RulesError::Io { .. }) => {}
        Err(error) => tracing::warn!(%error, "the names of the layers were not read"),
    }
    Project {
        layering,
        ..project
    }
}

/// Last segment of the path; the whole path if there is none (`/`).
fn folder_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
