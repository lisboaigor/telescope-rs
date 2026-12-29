//! Files inside of the module of another one. In Rust, a module and what is inside of it use each
//! other all the time: they are the same subject in several files, and not a cycle to undo.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::layers::{self, Weights};
use crate::model::{FileId, Project};

/// Which file declares each one.
#[derive(Debug, Clone, Default)]
pub struct Nesting {
    parents: HashMap<FileId, FileId>,
}

/// The nesting of the files of a project.
#[must_use]
pub fn nesting(project: &Project) -> Nesting {
    let mut parents = HashMap::new();
    for (file, children) in project.files.iter().zip(&project.imports.children) {
        for &child in children {
            parents.entry(child).or_insert(file.id);
        }
    }
    Nesting { parents }
}

impl Nesting {
    /// Whether `file` is inside of the module of `outer`, at any depth.
    #[must_use]
    pub fn is_inside(&self, file: FileId, outer: FileId) -> bool {
        // A file that declares itself through others would never end.
        let above = std::iter::successors(Some(file), |file| self.parents.get(file).copied());
        let mut above = above.skip(1).take(self.parents.len());
        above.any(|file| file == outer)
    }
}

/// Whether the imports in one of the directions between two groups of files, if not in both,
/// only go from inside of a module to the file of that module. `false` if they do not use each
/// other.
#[must_use]
pub fn is_nested(project: &Project, a: &[FileId], b: &[FileId]) -> bool {
    let nesting = nesting(project);
    let only_goes_out = |from: &[FileId], to: &[FileId]| {
        let pairs = from.iter().flat_map(|&file| {
            let imports = project.imports.imports[file.0 as usize].iter();
            imports.map(move |&import| (file, import))
        });
        let mut pairs = pairs.filter(|(_, import)| to.contains(import)).peekable();
        pairs.peek().is_some() && pairs.all(|(file, import)| nesting.is_inside(file, import))
    };
    only_goes_out(a, b) || only_goes_out(b, a)
}

/// The edges between groups of files that count to find layers and cycles. `groups` says which
/// group each file is in, and `edges` has the imports behind each edge.
///
/// What goes from inside of a module to its own file is left out when it only closes a cycle
/// inside of that module. If the cycle goes through the outside, it is between subjects.
pub(crate) fn structural(
    project: &Project,
    groups: &HashMap<FileId, usize>,
    edges: &Imports,
) -> BTreeSet<(usize, usize)> {
    let nesting = nesting(project);
    let is_dropped = |(inner, outer): (usize, usize), pairs: &[(FileId, FileId)]| {
        let mut goes_out = pairs.iter();
        if !goes_out.all(|&(file, import)| nesting.is_inside(file, import)) {
            return false;
        }
        let owners: BTreeSet<FileId> = pairs.iter().map(|&(_, import)| import).collect();
        let place_of = |group: usize| {
            let files = groups.iter().filter(|&(_, &other)| other == group);
            let mut files = files.map(|(&file, _)| file);
            let is_owner = |test: &dyn Fn(FileId) -> bool| owners.iter().any(|&owner| test(owner));
            files
                .find_map(|file| {
                    if is_owner(&|owner| nesting.is_inside(owner, file)) {
                        Some(Place::Above)
                    } else if is_owner(&|owner| nesting.is_inside(file, owner)) {
                        Some(Place::Inside)
                    } else {
                        None
                    }
                })
                .unwrap_or(Place::Outside)
        };
        way_back(edges, outer, inner, place_of) == Some(Place::Inside)
    };
    let kept = edges
        .iter()
        .filter(|(edge, pairs)| !is_dropped(**edge, pairs));
    kept.map(|(&edge, _)| edge).collect()
}

/// The imports behind each edge between two groups.
pub(crate) type Imports = BTreeMap<(usize, usize), Vec<(FileId, FileId)>>;

/// Where something is, seen from a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// It contains the module.
    Above,
    /// The module contains it.
    Inside,
    /// Somewhere else.
    Outside,
}

/// How to get from a module to something inside of it: through the outside, if there is such a
/// way, or only through the inside. `None` if there is no way. What contains the module leads
/// everywhere, so no way goes through it.
fn way_back(
    edges: &Imports,
    outer: usize,
    inner: usize,
    place_of: impl Fn(usize) -> Place,
) -> Option<Place> {
    let mut found = None;
    // Each group, and whether the way to it has been outside.
    let mut pending = vec![(outer, false)];
    let mut seen = BTreeSet::from([(outer, false)]);
    while let Some((group, was_outside)) = pending.pop() {
        for &(_, to) in edges
            .range((group, 0)..=(group, usize::MAX))
            .map(|(edge, _)| edge)
        {
            if to == inner {
                if was_outside {
                    return Some(Place::Outside);
                }
                found = Some(Place::Inside);
                continue;
            }
            let place = place_of(to);
            let next = (to, was_outside || place == Place::Outside);
            if to != outer && place != Place::Above && seen.insert(next) {
                pending.push(next);
            }
        }
    }
    found
}

/// Which modules each one uses, for the layers, and how many imports there are between each two.
pub(crate) fn module_uses(project: &Project) -> (Vec<Vec<usize>>, Weights) {
    let module = |file: FileId| super::module_of(project, file).0 as usize;
    let groups = project.files.iter().map(|file| (file.id, module(file.id)));
    let groups: HashMap<FileId, usize> = groups.collect();
    let mut edges: Imports = Imports::new();
    for (file, imports) in project.files.iter().zip(&project.imports.imports) {
        for &import in imports {
            let edge = (groups[&file.id], groups[&import]);
            if edge.0 != edge.1 {
                edges.entry(edge).or_default().push((file.id, import));
            }
        }
    }
    let mut uses = vec![Vec::new(); project.modules.len()];
    for (from, to) in structural(project, &groups, &edges) {
        uses[from].push(to);
    }
    let weights = edges
        .iter()
        .map(|(&edge, pairs)| (edge, pairs.len() as u32));
    (uses, weights.collect())
}

/// Groups of files that depend on each other, without what is only between a module and what is
/// inside of it.
#[must_use]
pub fn file_cycles(project: &Project) -> Vec<Vec<FileId>> {
    let mut edges: Imports = Imports::new();
    for (file, import) in super::used_imports(project) {
        let edge = (file.0 as usize, import.0 as usize);
        edges.entry(edge).or_default().push((file, import));
    }
    let files = project.files.iter().map(|file| file.id);
    let groups = files.map(|file| (file, file.0 as usize)).collect();
    let mut uses = vec![Vec::new(); project.files.len()];
    for (from, to) in structural(project, &groups, &edges) {
        uses[from].push(to);
    }
    let (_, cycles) = layers::order(&uses);
    let files = |cycle: Vec<usize>| {
        cycle
            .into_iter()
            .map(|index| project.files[index].id)
            .collect()
    };
    cycles.into_iter().map(files).collect()
}
