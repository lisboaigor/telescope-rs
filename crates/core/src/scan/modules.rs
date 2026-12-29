//! Decides what a module is.
//!
//! 1. Every folder with a `Cargo.toml` that has `[package]`, with a `package.json` or with a
//!    manifest of a described language is a module. A file belongs to the **nearest** manifest above
//!    it; with none, to a module named after the root. An invalid manifest is
//!    ignored with a warning.
//! 2. If that yields a single module, it is split: each first-level folder inside
//!    `src/` (or inside the root, without `src/`) becomes a module, and the loose
//!    files stay in a module named after the package. Folders with nothing but another
//!    one, as in `src/main/java/com/shop`, are walked through first.
//!
//! Only modules with at least one source file count.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::manifest;
use crate::model::{FileId, Folder, FolderId, Language, Languages, Module, ModuleId, SourceFile};

/// A module that has no id yet.
struct Draft {
    name: String,
    /// Positions in `files`, in ascending order.
    files: Vec<usize>,
}

/// Modules by root folder. The `BTreeMap` gives the path order.
type Drafts<'a> = BTreeMap<&'a Path, Draft>;

/// Groups the files into modules and folders. The ids are final, and the
/// [`FileId`] of a file is its position in `files`.
#[must_use]
pub fn group(
    root: &Path,
    languages: &Languages,
    files: &[(PathBuf, Language)],
) -> (Vec<Module>, Vec<Folder>, Vec<SourceFile>) {
    let drafts = split_single(by_manifest(root, languages, files), files);

    let mut modules = Vec::with_capacity(drafts.len());
    let mut folders = Vec::new();
    for (module_root, draft) in drafts {
        let id = ModuleId(modules.len() as u32);
        // The module root is the smallest path, so it is the first folder created.
        modules.push(Module {
            id,
            name: draft.name,
            root: FolderId(folders.len() as u32),
            summary: None,
            main: None,
            programs: Vec::new(),
            offers: Vec::new(),
        });
        add_folders(&mut folders, id, module_root, &draft.files, files);
    }
    let folder_of: HashMap<FileId, FolderId> = folders
        .iter()
        .flat_map(|folder| folder.files.iter().map(|&file| (file, folder.id)))
        .collect();

    let files = files
        .iter()
        .enumerate()
        .map(|(index, (path, language))| {
            let id = FileId(index as u32);
            SourceFile {
                id,
                folder: folder_of[&id],
                path: path.clone(),
                language: *language,
                commits: 0,
            }
        })
        .collect();
    (modules, folders, files)
}

/// Rule 1: each file goes to the nearest manifest.
fn by_manifest<'a>(
    root: &Path,
    languages: &Languages,
    files: &'a [(PathBuf, Language)],
) -> Drafts<'a> {
    let mut names: HashMap<&Path, Option<String>> = HashMap::new();
    let mut drafts = Drafts::new();
    for (index, (path, _)) in files.iter().enumerate() {
        let (folder, name) = path
            .ancestors()
            .skip(1)
            .find_map(|folder| {
                names
                    .entry(folder)
                    .or_insert_with(|| package_name(languages, &root.join(folder)))
                    .clone()
                    .map(|name| (folder, name))
            })
            .unwrap_or_else(|| (Path::new(""), super::folder_name(root)));
        add_file(&mut drafts, folder, name, index);
    }
    drafts
}

/// Rule 2: splits the module, if there is only one.
fn split_single<'a>(mut drafts: Drafts<'a>, files: &'a [(PathBuf, Language)]) -> Drafts<'a> {
    if drafts.len() != 1 {
        return drafts;
    }
    let Some((base, package)) = drafts.pop_first() else {
        return drafts;
    };
    let src = base.join("src");
    let top = if files.iter().any(|(path, _)| path.starts_with(&src)) {
        src.as_path()
    } else {
        base
    };
    let top = first_fork(top, files);
    for index in package.files {
        let (folder, name) = files[index]
            .0
            .ancestors()
            .skip(1)
            .find(|folder| folder.parent() == Some(&top))
            .map_or_else(
                || (base, package.name.clone()),
                |folder| (folder, super::folder_name(folder)),
            );
        add_file(&mut drafts, folder, name, index);
    }
    drafts
}

/// The first folder, from `top` down, with a file or with more than one folder.
fn first_fork(top: &Path, files: &[(PathBuf, Language)]) -> PathBuf {
    let mut top = top.to_path_buf();
    loop {
        let inside = files
            .iter()
            .filter_map(|(path, _)| path.strip_prefix(&top).ok());
        let mut only: Option<&Path> = None;
        for path in inside {
            let mut parts = path.components();
            let (Some(first), Some(_)) = (parts.next(), parts.next()) else {
                return top;
            };
            let first = Path::new(first.as_os_str());
            if only.is_some_and(|only| only != first) {
                return top;
            }
            only = Some(first);
        }
        let Some(only) = only else {
            return top;
        };
        top = top.join(only);
    }
}

fn add_file<'a>(drafts: &mut Drafts<'a>, folder: &'a Path, name: String, file: usize) {
    drafts
        .entry(folder)
        .or_insert_with(|| Draft {
            name,
            files: Vec::new(),
        })
        .files
        .push(file);
}

/// Creates the folders of a module, each parent before its children.
fn add_folders(
    folders: &mut Vec<Folder>,
    module: ModuleId,
    module_root: &Path,
    members: &[usize],
    files: &[(PathBuf, Language)],
) {
    let paths: BTreeSet<&Path> = members
        .iter()
        .flat_map(|&file| files[file].0.ancestors().skip(1))
        .filter(|folder| folder.starts_with(module_root))
        .collect();

    let mut ids: HashMap<&Path, FolderId> = HashMap::with_capacity(paths.len());
    for path in paths {
        let id = FolderId(folders.len() as u32);
        let parent = path.parent().and_then(|parent| ids.get(parent)).copied();
        if let Some(parent) = parent {
            folders[parent.0 as usize].folders.push(id);
        }
        ids.insert(path, id);
        folders.push(Folder {
            id,
            module,
            parent,
            path: path.to_path_buf(),
            folders: Vec::new(),
            files: Vec::new(),
        });
    }

    for &file in members {
        if let Some(folder) = files[file].0.parent().and_then(|parent| ids.get(parent)) {
            folders[folder.0 as usize].files.push(FileId(file as u32));
        }
    }
}

/// Name of the package declared in `folder`. `None` if it is not a module.
fn package_name(languages: &Languages, folder: &Path) -> Option<String> {
    manifest::cargo(folder)
        .and_then(|manifest| manifest.package)
        .map(|package| package.name)
        .or_else(|| {
            manifest::npm(folder)
                .map(|manifest| manifest.name.unwrap_or_else(|| super::folder_name(folder)))
        })
        .or_else(|| {
            let (manifest, path) = manifest::described(languages, folder)?;
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let named = manifest.name.as_ref();
            let name = named.and_then(|pattern| pattern.find(&text, "name"));
            // Of a whole address, as in Go, the end.
            let name = name.map(|name| name.rsplit(['/', ':']).next().unwrap_or(name).to_owned());
            let is_named_file = manifest.file.starts_with("*.");
            let stem = path.file_stem().filter(|_| is_named_file);
            let stem = stem.map(|stem| stem.to_string_lossy().into_owned());
            Some(name.or(stem).unwrap_or_else(|| super::folder_name(folder)))
        })
}
