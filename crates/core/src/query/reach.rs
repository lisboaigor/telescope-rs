//! Following the imports beyond the direct neighbors.

use std::collections::{BTreeMap, VecDeque};

use crate::model::{FileId, Link, ModuleId, Project};

/// What a change reaches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Impact {
    /// Every file that depends on the origin, with its distance: 1 imports it directly.
    /// From the closest to the farthest.
    pub files: Vec<(FileId, u32)>,
    /// The same files counted by module, from the most to the least affected.
    pub modules: Vec<Link<ModuleId>>,
}

/// Everything that depends on `origin`, directly or not. The origin itself is left out.
#[must_use]
pub fn impact(project: &Project, origin: &[FileId]) -> Impact {
    let mut distances = vec![None; project.files.len()];
    let mut queue = VecDeque::new();
    for &file in origin {
        distances[file.0 as usize] = Some(0);
        queue.push_back((file, 0));
    }
    let mut files = Vec::new();
    while let Some((file, distance)) = queue.pop_front() {
        for &importer in &project.imports.importers[file.0 as usize] {
            let known = &mut distances[importer.0 as usize];
            if known.is_none() {
                *known = Some(distance + 1);
                files.push((importer, distance + 1));
                queue.push_back((importer, distance + 1));
            }
        }
    }
    let modules = by_module(project, files.iter().map(|&(file, _)| file));
    Impact { files, modules }
}

/// Files counted by module, from the most to the least.
#[must_use]
pub fn by_module(project: &Project, files: impl Iterator<Item = FileId>) -> Vec<Link<ModuleId>> {
    let mut counts: BTreeMap<ModuleId, u32> = BTreeMap::new();
    for file in files {
        *counts.entry(super::module_of(project, file)).or_default() += 1;
    }
    super::heaviest_first(counts)
}

/// Shortest chain of imports from a file of `from` to one of `to`, both included. Each
/// file imports the next one.
#[must_use]
pub fn path(project: &Project, from: &[FileId], to: &[FileId]) -> Option<Vec<FileId>> {
    let mut previous: Vec<Option<FileId>> = vec![None; project.files.len()];
    let mut seen = vec![false; project.files.len()];
    let mut is_goal = vec![false; project.files.len()];
    for file in to {
        is_goal[file.0 as usize] = true;
    }
    let mut queue: VecDeque<FileId> = from.iter().copied().collect();
    for file in from {
        seen[file.0 as usize] = true;
    }
    while let Some(file) = queue.pop_front() {
        if is_goal[file.0 as usize] {
            let mut path: Vec<_> =
                std::iter::successors(Some(file), |file| previous[file.0 as usize]).collect();
            path.reverse();
            return Some(path);
        }
        for &next in &project.imports.imports[file.0 as usize] {
            if !std::mem::replace(&mut seen[next.0 as usize], true) {
                previous[next.0 as usize] = Some(file);
                queue.push_back(next);
            }
        }
    }
    None
}

/// One side of a cycle: the imports from a module to another one of the same cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleLink {
    /// Module that imports.
    pub from: ModuleId,
    /// Module imported.
    pub to: ModuleId,
    /// Each import: who imports and what.
    pub pairs: Vec<(FileId, FileId)>,
}

/// Links that make up the cycle `module` is in, from the weakest to the strongest: the
/// first one is almost always where the cycle can be undone. Empty without a cycle.
#[must_use]
pub fn cycle_links(project: &Project, module: ModuleId) -> Vec<CycleLink> {
    let cycles = &project.layering.cycles;
    let Some(cycle) = cycles.iter().find(|cycle| cycle.contains(&module)) else {
        return Vec::new();
    };
    let mut links: BTreeMap<(ModuleId, ModuleId), Vec<(FileId, FileId)>> = BTreeMap::new();
    for (file, imports) in project.files.iter().zip(&project.imports.imports) {
        let from = super::module_of(project, file.id);
        if !cycle.contains(&from) {
            continue;
        }
        for &import in imports {
            let to = super::module_of(project, import);
            if to != from && cycle.contains(&to) {
                links.entry((from, to)).or_default().push((file.id, import));
            }
        }
    }
    let mut links: Vec<_> = links
        .into_iter()
        .map(|((from, to), pairs)| CycleLink { from, to, pairs })
        .collect();
    links.sort_by_key(|link| link.pairs.len());
    links
}
