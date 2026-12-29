//! The project as levels, one inside of the other: areas, modules, folders and files. Every level
//! has the same shape, and its links are told between things of the same level.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::{Hit, Nesting, nesting};
use crate::layers;
use crate::model::{FileId, FolderId, ModuleId, Project};

/// Position of a level in its [`Levels`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LevelId(pub u32);

/// What a level is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Everything.
    Project,
    /// Modules that go together, by their names or by where they are.
    Area,
    /// A module.
    Module(ModuleId),
    /// A folder of a module.
    Folder(FolderId),
    /// A file.
    File(FileId),
}

/// A part of the project, with what is inside of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    /// Its name inside of the level it is in.
    pub name: String,
    /// What it is.
    pub place: Place,
    /// The level it is in. Only the project has none.
    pub parent: Option<LevelId>,
    /// What is directly inside.
    pub children: Vec<LevelId>,
    /// How many files it has, at any depth.
    pub files: u32,
    /// The levels inside of it, at any depth, are those from it up to this one, which is not.
    end: u32,
}

/// A side of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    /// Who uses it.
    Users,
    /// What it uses.
    Used,
}

/// How two levels are linked, seen from the first one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// It only uses the other.
    Uses,
    /// It is only used by the other.
    UsedBy,
    /// They depend on each other.
    Cycle,
    /// They use each other, but it is inside of the module of the other: a single subject.
    Inside,
    /// The same, the other way around.
    Around,
}

/// The other side of the links of a level. Both are in the closest level that has the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Neighbor {
    /// Which one.
    pub level: LevelId,
    /// Imports from here to there.
    pub uses: u32,
    /// Imports from there to here.
    pub used_by: u32,
    /// What it is.
    pub relation: Relation,
}

impl Neighbor {
    /// Imports on one side.
    #[must_use]
    pub const fn imports(&self, side: Side) -> u32 {
        match side {
            Side::Users => self.used_by,
            Side::Used => self.uses,
        }
    }
}

/// What is directly inside of a level, from who uses to what is used.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    /// Each one above what it uses, but for the cycles.
    pub layers: Vec<Vec<LevelId>>,
    /// Those without a link to any other here.
    pub apart: Vec<LevelId>,
}

impl Order {
    /// All of them, in order.
    pub fn all(&self) -> impl Iterator<Item = LevelId> {
        self.layers.iter().flatten().chain(&self.apart).copied()
    }
}

/// The levels of a project. The links of each one are counted when they are first asked for.
#[derive(Debug, Clone)]
pub struct Levels {
    project: Arc<Project>,
    nesting: Nesting,
    /// Each one is followed by everything inside of it.
    levels: Vec<Level>,
    of_module: HashMap<ModuleId, LevelId>,
    of_folder: HashMap<FolderId, LevelId>,
    of_file: Vec<LevelId>,
    neighbors: Vec<OnceLock<Vec<Neighbor>>>,
    orders: Vec<OnceLock<Order>>,
}

/// Up to this many modules, all of them are at the top: with few there is nothing to group.
const FEW_MODULES: usize = 12;

/// The levels of a project.
#[must_use]
pub fn levels(project: Arc<Project>) -> Levels {
    let mut tree = Tree {
        project: &project,
        levels: Vec::new(),
        of_module: HashMap::new(),
        of_folder: HashMap::new(),
        of_file: vec![LevelId::PROJECT; project.files.len()],
    };
    let root = tree.open(project.name.clone(), Place::Project, None);
    if project.modules.len() <= FEW_MODULES {
        for module in &project.modules {
            tree.module(short_name(&project, module.id).to_owned(), module.id, root);
        }
    } else {
        let by_name = are_dotted(&project);
        let mut group = grouped(&project, by_name);
        // What all of them have in common says nothing.
        while group.inner.len() == 1 {
            for &module in &group.modules {
                tree.module(short_name(&project, module).to_owned(), module, root);
            }
            let Some((_, only)) = group.inner.pop_first() else {
                break;
            };
            group = only;
        }
        for &module in &group.modules {
            tree.module(short_name(&project, module).to_owned(), module, root);
        }
        for (name, group) in group.inner {
            tree.area(name, group, by_name, root);
        }
    }
    tree.close(root);
    let Tree {
        levels,
        of_module,
        of_folder,
        of_file,
        ..
    } = tree;
    let count = levels.len();
    Levels {
        nesting: nesting(&project),
        project,
        levels,
        of_module,
        of_folder,
        of_file,
        neighbors: vec![OnceLock::new(); count],
        orders: vec![OnceLock::new(); count],
    }
}

/// Name of a module without that of the project in front, which packages of the same project
/// usually repeat: `shop-core` in the project `shop` is `core`.
#[must_use]
pub fn short_name(project: &Project, module: ModuleId) -> &str {
    let name = project.modules[module.0 as usize].name.as_str();
    name.strip_prefix(project.name.as_str())
        .and_then(|rest| rest.strip_prefix(['-', '_', '/']))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(name)
}

/// The outermost folder of a module that has something to choose: those that only lead to another
/// one, such as a lonely `src`, are skipped.
#[must_use]
pub fn top_folder(project: &Project, module: ModuleId) -> FolderId {
    let root = project.modules[module.0 as usize].root;
    lonely(project, root).last().copied().unwrap_or(root)
}

/// The folder and, while there is nothing but another one inside, that one too.
fn lonely(project: &Project, folder: FolderId) -> Vec<FolderId> {
    let mut chain = vec![folder];
    let mut current = &project.folders[folder.0 as usize];
    while let ([], &[only]) = (current.files.as_slice(), current.folders.as_slice()) {
        chain.push(only);
        current = &project.folders[only.0 as usize];
    }
    chain
}

/// Whether the names of the modules say where each one belongs, as in `Shop.Sales.Api`.
fn are_dotted(project: &Project) -> bool {
    let dotted = project.modules.iter();
    let dotted = dotted.filter(|module| module.name.contains('.')).count();
    dotted * 2 > project.modules.len()
}

/// Modules by the parts of their names or of their folders.
#[derive(Debug, Default)]
struct Group {
    modules: Vec<ModuleId>,
    inner: BTreeMap<String, Group>,
}

fn grouped(project: &Project, by_name: bool) -> Group {
    let mut all = Group::default();
    for module in &project.modules {
        let parts: Vec<String> = if by_name {
            module.name.split('.').map(str::to_owned).collect()
        } else {
            let root = &project.folders[module.root.0 as usize].path;
            let parts = root.components();
            parts
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect()
        };
        let group = parts
            .into_iter()
            .fold(&mut all, |group, part| group.inner.entry(part).or_default());
        group.modules.push(module.id);
    }
    all
}

/// The levels while they are being found.
struct Tree<'a> {
    project: &'a Project,
    levels: Vec<Level>,
    of_module: HashMap<ModuleId, LevelId>,
    of_folder: HashMap<FolderId, LevelId>,
    of_file: Vec<LevelId>,
}

impl Tree<'_> {
    fn open(&mut self, name: String, place: Place, parent: Option<LevelId>) -> LevelId {
        let id = LevelId(self.levels.len() as u32);
        self.levels.push(Level {
            name,
            place,
            parent,
            children: Vec::new(),
            files: 0,
            end: id.0 + 1,
        });
        if let Some(parent) = parent {
            self.levels[parent.0 as usize].children.push(id);
        }
        id
    }

    /// Everything inside of it is known.
    fn close(&mut self, id: LevelId) {
        let end = self.levels.len() as u32;
        let inside = &self.levels[id.0 as usize..];
        let files = inside.iter();
        let files = files.filter(|level| matches!(level.place, Place::File(_)));
        let files = files.count() as u32;
        let level = &mut self.levels[id.0 as usize];
        (level.end, level.files) = (end, files);
    }

    fn area(&mut self, mut name: String, mut group: Group, by_name: bool, parent: LevelId) {
        // An area with nothing but another one is not a level.
        while group.modules.is_empty() && group.inner.len() == 1 {
            let Some((next, only)) = group.inner.pop_first() else {
                break;
            };
            name.push(if by_name { '.' } else { '/' });
            name.push_str(&next);
            group = only;
        }
        let project = self.project;
        let own_name = |module| match by_name {
            true => name.clone(),
            false => short_name(project, module).to_owned(),
        };
        if group.inner.is_empty() {
            for module in group.modules {
                self.module(own_name(module), module, parent);
            }
            return;
        }
        let area = self.open(name.clone(), Place::Area, Some(parent));
        for module in group.modules {
            self.module(own_name(module), module, area);
        }
        for (name, group) in group.inner {
            self.area(name, group, by_name, area);
        }
        self.close(area);
    }

    fn module(&mut self, name: String, module: ModuleId, parent: LevelId) {
        let id = self.open(name, Place::Module(module), Some(parent));
        self.of_module.insert(module, id);
        let root = self.project.modules[module.0 as usize].root;
        self.folder(&lonely(self.project, root), id);
        self.close(id);
    }

    /// What is in the last folder of a chain, inside of `level`.
    fn folder(&mut self, chain: &[FolderId], level: LevelId) {
        let project = self.project;
        self.of_folder
            .extend(chain.iter().map(|&folder| (folder, level)));
        let Some(folder) = chain.last() else {
            return;
        };
        let folder = &project.folders[folder.0 as usize];
        for &inner in &folder.folders {
            let chain = lonely(project, inner);
            let last = chain.last().unwrap_or(&inner);
            let path = &project.folders[last.0 as usize].path;
            let name = path.strip_prefix(&folder.path).unwrap_or(path);
            let name = format!("{}/", name.display());
            let place = Place::Folder(*last);
            let id = self.open(name, place, Some(level));
            self.folder(&chain, id);
            self.close(id);
        }
        for &file in &folder.files {
            let path = &project.files[file.0 as usize].path;
            let name = path.file_name().unwrap_or(path.as_os_str());
            let name = name.to_string_lossy().into_owned();
            let id = self.open(name, Place::File(file), Some(level));
            self.of_file[file.0 as usize] = id;
            self.close(id);
        }
    }
}

impl LevelId {
    /// The whole project.
    pub const PROJECT: Self = Self(0);
}

impl Levels {
    /// The level with this id.
    #[must_use]
    pub fn get(&self, id: LevelId) -> &Level {
        &self.levels[id.0 as usize]
    }

    /// The level of a module, folder or file. Of a folder that only leads to another one, the
    /// one that has something to choose.
    #[must_use]
    pub fn of(&self, hit: Hit) -> LevelId {
        let found = match hit {
            Hit::Module(module) => self.of_module.get(&module),
            Hit::Folder(folder) => self.of_folder.get(&folder),
            Hit::File(file) => self.of_file.get(file.0 as usize),
        };
        found.copied().unwrap_or(LevelId::PROJECT)
    }

    /// The levels from the project down to this one, both included.
    #[must_use]
    pub fn path(&self, id: LevelId) -> Vec<LevelId> {
        let mut path: Vec<_> = std::iter::successors(Some(id), |&id| self.get(id).parent).collect();
        path.reverse();
        path
    }

    /// Whether `inner` is `outer` or is inside of it.
    #[must_use]
    pub fn is_inside(&self, inner: LevelId, outer: LevelId) -> bool {
        (outer.0..self.get(outer).end).contains(&inner.0)
    }

    /// The part of `outer` that has `inner`. `None` if it is not inside.
    #[must_use]
    pub fn part_with(&self, outer: LevelId, inner: LevelId) -> Option<LevelId> {
        if !self.is_inside(inner, outer) {
            return None;
        }
        let mut above = std::iter::successors(Some(inner), |&id| self.get(id).parent);
        above.find(|&id| self.get(id).parent == Some(outer))
    }

    /// All the files of a level.
    pub fn files(&self, id: LevelId) -> impl Iterator<Item = FileId> {
        let inside = &self.levels[id.0 as usize..self.get(id).end as usize];
        inside.iter().filter_map(|level| match level.place {
            Place::File(file) => Some(file),
            _ => None,
        })
    }

    /// Files on the other side of the imports of `file`. A Rust `mod name;` is left out: it says
    /// where a file is, which the levels already do.
    fn other_side(&self, file: FileId, side: Side) -> impl Iterator<Item = FileId> {
        let graph = &self.project.imports;
        let others = match side {
            Side::Users => &graph.importers[file.0 as usize],
            Side::Used => &graph.imports[file.0 as usize],
        };
        others.iter().copied().filter(move |&other| {
            let (from, to) = match side {
                Side::Users => (other, file),
                Side::Used => (file, other),
            };
            graph.declared[from.0 as usize].binary_search(&to).is_err()
        })
    }

    /// Everything linked to a level, in the order of the levels. A file far away counts for the
    /// part that has it, in the closest level that has both.
    #[must_use]
    pub fn neighbors(&self, id: LevelId) -> &[Neighbor] {
        self.neighbors[id.0 as usize].get_or_init(|| {
            // Imports in each direction, and whether all of them only go from inside of a module
            // to its own file.
            let mut found: BTreeMap<LevelId, [(u32, bool); 2]> = BTreeMap::new();
            for file in self.files(id) {
                for (index, side) in [Side::Used, Side::Users].into_iter().enumerate() {
                    for other in self.other_side(file, side) {
                        let Some(part) = self.beside(id, self.of_file[other.0 as usize]) else {
                            continue;
                        };
                        let (from, to) = match side {
                            Side::Used => (file, other),
                            Side::Users => (other, file),
                        };
                        let (count, goes_out) =
                            &mut found.entry(part).or_insert([(0, true); 2])[index];
                        *count += 1;
                        *goes_out = *goes_out && self.nesting.is_inside(from, to);
                    }
                }
            }
            let found = found.into_iter();
            let neighbors = found.map(|(level, [(uses, is_inside), (used_by, is_around)])| {
                let relation = match (uses, used_by) {
                    (_, 0) => Relation::Uses,
                    (0, _) => Relation::UsedBy,
                    _ if is_inside => Relation::Inside,
                    _ if is_around => Relation::Around,
                    _ => Relation::Cycle,
                };
                Neighbor {
                    level,
                    uses,
                    used_by,
                    relation,
                }
            });
            neighbors.collect()
        })
    }

    /// What has `other` in the closest level that has both. `None` if one is inside of the other.
    fn beside(&self, id: LevelId, other: LevelId) -> Option<LevelId> {
        if self.is_inside(other, id) {
            return None;
        }
        let mut part = other;
        while let Some(parent) = self.get(part).parent {
            if self.is_inside(id, parent) {
                return Some(part);
            }
            part = parent;
        }
        None
    }

    /// Those linked to a level on one side, from the strongest link to the weakest.
    #[must_use]
    pub fn linked(&self, id: LevelId, side: Side) -> Vec<Neighbor> {
        let neighbors = self.neighbors(id).iter().copied();
        let mut linked: Vec<_> = neighbors.filter(|it| it.imports(side) > 0).collect();
        linked.sort_by_key(|neighbor| Reverse(neighbor.imports(side)));
        linked
    }

    /// What is directly inside of a level, in layers.
    #[must_use]
    pub fn order(&self, id: LevelId) -> &Order {
        self.orders[id.0 as usize].get_or_init(|| {
            let parts = &self.get(id).children;
            let is_part = |other: LevelId| self.get(other).parent == Some(id);
            let position: HashMap<LevelId, usize> = parts.iter().copied().zip(0..).collect();
            // What goes from inside of a module to its own file does not make a cycle.
            let is_above =
                |neighbor: &&Neighbor| neighbor.uses > 0 && neighbor.relation != Relation::Inside;
            let siblings = |part: LevelId| {
                let neighbors = self.neighbors(part).iter();
                neighbors.filter(move |neighbor| is_part(neighbor.level))
            };
            let uses: Vec<Vec<usize>> = parts
                .iter()
                .map(|&part| {
                    let used = siblings(part).filter(is_above);
                    used.map(|neighbor| position[&neighbor.level]).collect()
                })
                .collect();
            let is_linked = |part: LevelId| siblings(part).next().is_some();
            let layers: Vec<Vec<LevelId>> = if self.are_layers_named(id) {
                let layers = self.project.layering.layers.iter();
                layers
                    .map(|layer| {
                        let modules = layer.iter().map(|&module| self.of(Hit::Module(module)));
                        modules.collect()
                    })
                    .collect()
            } else {
                // In a cycle, who uses more than it is used comes first.
                let net = |index: usize| {
                    let counts = siblings(parts[index]);
                    let counts = counts.map(|it| i64::from(it.uses) - i64::from(it.used_by));
                    Reverse(counts.sum::<i64>())
                };
                ordered(&uses, net)
                    .into_iter()
                    .map(|layer| layer.into_iter().map(|index| parts[index]).collect())
                    .collect()
            };
            let layers = layers.into_iter().map(|layer| {
                let linked = layer.into_iter().filter(|&part| is_linked(part));
                linked.collect::<Vec<_>>()
            });
            Order {
                layers: layers.filter(|layer| !layer.is_empty()).collect(),
                apart: parts
                    .iter()
                    .copied()
                    .filter(|&part| !is_linked(part))
                    .collect(),
            }
        })
    }

    /// Whether what is directly inside are all the modules, and the project names their layers.
    #[must_use]
    pub fn are_layers_named(&self, id: LevelId) -> bool {
        let is_whole = self.get(id).children.len() == self.project.modules.len();
        id == LevelId::PROJECT && is_whole && !self.project.layering.names.is_empty()
    }

    /// Where to start looking at a level: at the part with the most links.
    #[must_use]
    pub fn busiest(&self, id: LevelId) -> Option<LevelId> {
        let parts = self.order(id).all();
        parts
            .map(|part| (Reverse(self.neighbors(part).len()), part))
            .min_by_key(|&(links, _)| links)
            .map(|(_, part)| part)
    }

    /// Which parts of `open` hold the links of `origin` on one side, and how many imports there
    /// are in each one. Those that have the origin are left out.
    #[must_use]
    pub fn holding(&self, open: LevelId, origin: LevelId, side: Side) -> BTreeMap<LevelId, u32> {
        let mut parts = BTreeMap::new();
        for file in self.files(origin) {
            for other in self.other_side(file, side) {
                let other = self.of_file[other.0 as usize];
                let part = self.part_with(open, other);
                if let Some(part) = part.filter(|&part| !self.is_inside(origin, part)) {
                    *parts.entry(part).or_default() += 1;
                }
            }
        }
        parts
    }

    /// How many of `files` are in a level.
    #[must_use]
    pub fn count(&self, id: LevelId, files: &HashSet<FileId>) -> u32 {
        if files.is_empty() {
            return 0;
        }
        self.files(id).filter(|file| files.contains(file)).count() as u32
    }

    /// The same level in another scan, by its path. `None` if it is gone.
    #[must_use]
    pub fn same(&self, id: LevelId, new: &Self) -> Option<LevelId> {
        let folder = |id: FolderId| {
            let path = self.path_of(id);
            let mut folders = new.project.folders.iter();
            folders.find(|folder| folder.path == *path)
        };
        match self.get(id).place {
            Place::Project => Some(LevelId::PROJECT),
            Place::Area => {
                let parent = self.same(self.get(id).parent?, new)?;
                let mut parts = new.get(parent).children.iter().copied();
                parts.find(|&part| {
                    let part = new.get(part);
                    part.place == Place::Area && part.name == self.get(id).name
                })
            }
            Place::Module(module) => {
                let root = folder(self.project.modules[module.0 as usize].root)?;
                Some(new.of(Hit::Module(root.module)))
            }
            Place::Folder(id) => Some(new.of(Hit::Folder(folder(id)?.id))),
            Place::File(file) => {
                let path = &self.project.files[file.0 as usize].path;
                super::file_at(&new.project, path).map(|file| new.of(Hit::File(file)))
            }
        }
    }

    fn path_of(&self, folder: FolderId) -> &PathBuf {
        &self.project.folders[folder.0 as usize].path
    }

    /// Folder of a level, from the root of the project. `None` for what is not a single one.
    #[must_use]
    pub fn folder(&self, id: LevelId) -> Option<&Path> {
        match self.get(id).place {
            Place::Module(module) => {
                let root = self.project.modules[module.0 as usize].root;
                Some(self.path_of(root))
            }
            Place::Folder(folder) => Some(self.path_of(folder)),
            Place::Project | Place::Area | Place::File(_) => None,
        }
    }
}

/// Layers of a graph where cycles are untangled: inside of one, the nodes go by `rank`, and what
/// goes back up is left out.
fn ordered<K: Ord>(uses: &[Vec<usize>], rank: impl Fn(usize) -> K) -> Vec<Vec<usize>> {
    let sequence: Vec<usize> = layers::components(uses)
        .into_iter()
        .flat_map(|mut group| {
            group.sort_by_cached_key(|&node| (rank(node), node));
            group
        })
        .collect();
    let mut place = vec![0; uses.len()];
    for (index, &node) in sequence.iter().enumerate() {
        place[node] = index;
    }
    let mut depths = vec![0; uses.len()];
    for &node in &sequence {
        for &used in uses[node].iter().filter(|&&used| place[used] > place[node]) {
            depths[used] = depths[used].max(depths[node] + 1);
        }
    }
    let height = depths.iter().max().map_or(0, |deepest| deepest + 1);
    let mut layers = vec![Vec::new(); height];
    let mut nodes: Vec<usize> = (0..uses.len()).collect();
    nodes.sort_by_cached_key(|&node| (rank(node), node));
    for node in nodes {
        layers[depths[node]].push(node);
    }
    layers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cycle_is_untangled_and_the_rest_goes_down() {
        // 0 and 1 use each other, 0 more; 2 uses 0, and 1 uses 3.
        let uses = [vec![1], vec![0, 3], vec![0], vec![]];
        let layers = ordered(&uses, |node| node);
        assert_eq!(layers, [vec![2], vec![0], vec![1], vec![3]]);
    }
}
