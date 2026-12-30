//! Builds the imports of the project as it was in the base, and compares them with those of now.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::Changes;
use crate::imports::Reading;
use crate::model::{
    FileId, FolderId, Language, ModuleId, NewViolation, Project, Review, SourceFile,
};
use crate::{git, imports, query, rules};

/// Fills in `review` what differs from the project as it was at [`Review::since`].
#[must_use]
pub fn compare(
    project: &Project,
    readings: &[Reading],
    changes: &Changes,
    review: Review,
) -> Review {
    let before = as_it_was(project, readings, &review.since, changes);
    let moved = changes.moved.iter();
    let moved: Moved<'_> = moved.map(|(to, from)| (&**from, &**to)).collect();
    let old_imports = used(&before);
    let new_imports = used(project);
    let old_pairs: BTreeSet<_> = old_imports
        .iter()
        .map(|&pair| now_at(&moved, paths(&before, pair)))
        .collect();
    let new_pairs: BTreeSet<_> = new_imports
        .iter()
        .map(|&pair| paths(project, pair))
        .collect();

    let added_imports = new_imports
        .iter()
        .copied()
        .filter(|&pair| !old_pairs.contains(&paths(project, pair)));
    let removed_imports = old_pairs.difference(&new_pairs).cloned();

    Review {
        added_imports: added_imports.collect(),
        removed_imports: removed_imports.collect(),
        new_cycles: new_cycles(project, &before, &moved),
        new_module_links: new_module_links(project, &before),
        new_violations: new_violations(project, &before, &moved),
        new_libraries: new_libraries(project, &before),
        ..review
    }
}

/// The same project, with the files and the imports of the base. The ids are its own.
fn as_it_was(project: &Project, known: &[Reading], since: &str, changes: &Changes) -> Project {
    let languages = &project.languages;
    let mut files: Vec<SourceFile> = project
        .files
        .iter()
        .filter(|file| !changes.added.contains(&file.path))
        .cloned()
        .collect();
    let deleted = changes.deleted.iter().filter_map(|path| {
        let language = languages.of(path).filter(|&it| it != Language::Unknown)?;
        Some(SourceFile {
            id: FileId(u32::MAX),
            folder: folder_of(project, path),
            path: path.clone(),
            language,
            commits: 0,
        })
    });
    files.extend(deleted);
    files.sort_by(|a, b| a.path.cmp(&b.path));
    // Where each one is now, to take what was read of it. A deleted one is nowhere.
    let now: Vec<usize> = files.iter().map(|file| file.id.0 as usize).collect();
    for (index, file) in files.iter_mut().enumerate() {
        file.id = FileId(u32::try_from(index).unwrap_or(u32::MAX));
    }

    let readings = imports::map_in_parallel(&files, |file| {
        let is_changed =
            changes.modified.contains(&file.path) || changes.deleted.contains(&file.path);
        if !is_changed && let Some(read) = known.get(now[file.id.0 as usize]) {
            return read.clone();
        }
        let text = if is_changed {
            git::text_at(&project.root, since, &file.path).unwrap_or_default()
        } else {
            super::text(&project.root, &file.path)
        };
        imports::read(languages, file.language, &text)
    });
    let imports = imports::build_graph(&project.root, languages, &files, &readings);
    Project {
        files,
        imports,
        ..project.clone()
    }
}

/// The folder of the project that is closest above a path that may be gone.
fn folder_of(project: &Project, path: &Path) -> FolderId {
    let above = project
        .folders
        .iter()
        .filter(|folder| path.starts_with(&folder.path))
        .max_by_key(|folder| folder.path.as_os_str().len());
    above.map_or(FolderId(0), |folder| folder.id)
}

fn used(project: &Project) -> Vec<(FileId, FileId)> {
    query::used_imports(project).collect()
}

fn paths(project: &Project, (from, to): (FileId, FileId)) -> (PathBuf, PathBuf) {
    let path = |file: FileId| project.files[file.0 as usize].path.clone();
    (path(from), path(to))
}

/// Where each file of the base that moved is now: it is still the same file.
type Moved<'a> = HashMap<&'a Path, &'a Path>;

fn place_now(moved: &Moved<'_>, path: PathBuf) -> PathBuf {
    match moved.get(path.as_path()) {
        Some(now) => now.to_path_buf(),
        None => path,
    }
}

fn now_at(moved: &Moved<'_>, (from, to): (PathBuf, PathBuf)) -> (PathBuf, PathBuf) {
    (place_now(moved, from), place_now(moved, to))
}

fn new_cycles(project: &Project, before: &Project, moved: &Moved<'_>) -> Vec<Vec<FileId>> {
    let old: Vec<HashSet<PathBuf>> = query::file_cycles(before)
        .into_iter()
        .map(|cycle| {
            let files = cycle.into_iter();
            files
                .map(|file| place_now(moved, before.files[file.0 as usize].path.clone()))
                .collect()
        })
        .collect();
    let is_new = |cycle: &Vec<FileId>| {
        !old.iter().any(|old| {
            let mut files = cycle.iter();
            files.all(|file| old.contains(project.files[file.0 as usize].path.as_path()))
        })
    };
    query::file_cycles(project)
        .into_iter()
        .filter(is_new)
        .collect()
}

fn new_module_links(project: &Project, before: &Project) -> Vec<(ModuleId, ModuleId)> {
    let old = query::module_uses(before).0;
    let new = query::module_uses(project).0;
    let added = new.iter().enumerate().flat_map(|(from, uses)| {
        let old = old.get(from);
        let added = uses
            .iter()
            .filter(move |to| !old.is_some_and(|old| old.contains(to)));
        added.map(move |&to| (ModuleId(from as u32), ModuleId(to as u32)))
    });
    added.collect()
}

fn new_violations(project: &Project, before: &Project, moved: &Moved<'_>) -> Vec<NewViolation> {
    // Without rules, or with ones that `check` refuses, there is nothing to break.
    let Ok(rules) = rules::read(&project.root) else {
        return Vec::new();
    };
    let Ok(now) = rules::check(project, &rules) else {
        return Vec::new();
    };
    let old: BTreeSet<_> = rules::check(before, &rules)
        .unwrap_or_default()
        .into_iter()
        .map(|violation| now_at(moved, paths(before, (violation.from, violation.to))))
        .collect();
    now.into_iter()
        .filter(|violation| !old.contains(&paths(project, (violation.from, violation.to))))
        .map(|violation| NewViolation {
            from: violation.from,
            to: violation.to,
            because: rules.forbid[violation.rule].because.clone(),
        })
        .collect()
}

fn new_libraries(project: &Project, before: &Project) -> Vec<(FileId, String)> {
    let old: HashSet<&String> = before.imports.external.iter().flatten().collect();
    let mut seen = HashSet::new();
    let now = project.files.iter().flat_map(|file| {
        let libraries = &project.imports.external[file.id.0 as usize];
        libraries.iter().map(move |library| (file.id, library))
    });
    now.filter(|(_, library)| !old.contains(library) && seen.insert(library.as_str()))
        .map(|(file, library)| (file, library.clone()))
        .collect()
}
