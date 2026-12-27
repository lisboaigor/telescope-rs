//! What the map, the module screen and the graph of a folder show: bands of boxes, from top to bottom, and
//! how each one relates to the focused one. No positions here: see
//! [`crate::layout`].

use std::collections::{BTreeMap, BTreeSet};

use ratatui::layout::Size;
use telescope_rs_core::model::{FileId, FolderId, Link, ModuleId, Project};
use telescope_rs_core::query::{self, Hit, Links, Part};

use crate::canvas::{self, Weight};

/// Something that has a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    /// A module.
    Module(ModuleId),
    /// A folder of the open module.
    Folder(FolderId),
    /// A file of the open folder.
    File(FileId),
}

/// A side of the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    /// Who uses it.
    Users,
    /// What it uses.
    Used,
}

impl From<Item> for Hit {
    fn from(item: Item) -> Self {
        match item {
            Item::Module(module) => Self::Module(module),
            Item::Folder(folder) => Self::Folder(folder),
            Item::File(file) => Self::File(file),
        }
    }
}

impl From<Part> for Item {
    fn from(part: Part) -> Self {
        match part {
            Part::Folder(folder) => Self::Folder(folder),
            Part::File(file) => Self::File(file),
        }
    }
}

/// Boxes side by side. If they do not fit, they take several rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Band {
    /// Name on the left. At most 7 cells, so that no line runs over it.
    pub label: String,
    /// Boxes, from left to right.
    pub items: Vec<Item>,
    /// A layer that is neither the first nor the last: it may share a row with the next one.
    pub is_inner: bool,
}

impl Band {
    fn new(label: &str, items: Vec<Item>) -> Self {
        Self {
            label: label.to_owned(),
            items,
            is_inner: false,
        }
    }
}

/// How an item relates to the focused one, seen from the focus.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Relation {
    /// How much the focus uses the item.
    pub uses: u32,
    /// How much the item uses the focus.
    pub used_by: u32,
    /// Both are in the same cycle.
    pub cyclic: bool,
}

/// Everything a screen of boxes shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// Rows, from top to bottom.
    pub bands: Vec<Band>,
    /// Focused box.
    pub focus: Item,
    /// Items linked to the focus.
    pub relations: BTreeMap<Item, Relation>,
    /// Items one step further: who uses the users of the focus, and what is used by what it
    /// uses.
    pub near: BTreeMap<Item, Side>,
    /// Items of the same band that are linked in the same way, and may become a single box.
    pub alike: Vec<Vec<Item>>,
    /// Imports from the focus to the outside of the open folder, and from there to it, that no
    /// line here shows.
    pub outside: Option<[u32; 2]>,
    /// Boxes that stand for several items, by the first one. See [`grouped`].
    pub groups: BTreeMap<Item, Vec<Item>>,
    /// The folder everything is in, on the graph of a folder. It is the first box.
    pub container: Option<Item>,
    /// Where the lines start, when it is not the focus.
    pub hub: Option<Item>,
    /// The tabs of a file come above it.
    pub has_tabs: bool,
}

/// Room for the boxes on a stage: without its corners and the tabs.
#[must_use]
pub fn room(board: &Board, stage: Size) -> Size {
    // The tabs and an empty row.
    let tabs = if board.has_tabs { 2 } else { 0 };
    Size::new(
        stage.width.saturating_sub(2),
        stage.height.saturating_sub(2 + tabs),
    )
}

/// An edge of a graph: who uses, what is used and how much.
type Edge = (Item, Item, u32);

/// Cells for the label of a band.
const LABEL: u16 = 7;

/// The layers as bands. Those of the project may have names of their own.
fn layers(layers: Vec<Vec<Item>>, names: &[String]) -> Vec<Band> {
    let count = layers.len();
    let layers = layers.into_iter().enumerate();
    layers
        .map(|(index, items)| {
            let is_inner = index > 0 && index + 1 < count;
            let label = match names.get(index) {
                Some(name) if !name.is_empty() => canvas::fit(name, LABEL),
                _ if index == 0 => "Entries".into(),
                _ if !is_inner => "Base".into(),
                _ => layer_label(index + 1, index + 1, count),
            };
            Band {
                label,
                items,
                is_inner,
            }
        })
        .collect()
}

/// `2 of 7`, or `2–4/7` for layers that share a row. Without room for the total, only which ones.
#[must_use]
pub fn layer_label(first: usize, last: usize, count: usize) -> String {
    let texts = if first == last {
        [format!("{first} of {count}"), format!("{first}/{count}")]
    } else {
        [format!("{first}–{last}/{count}"), format!("{first}–{last}")]
    };
    let mut texts = texts.into_iter();
    let fitting = texts.find(|text| canvas::width(text) <= LABEL);
    fitting.unwrap_or_else(|| first.to_string())
}

/// Who uses the users of `focus`, and what is used by what it uses. An item on both sides counts
/// as a user: that is where a change of the focus arrives.
fn near(edges: &[Edge], focus: Item, relations: &BTreeMap<Item, Relation>) -> BTreeMap<Item, Side> {
    let is_new = |item: &Item| *item != focus && !relations.contains_key(item);
    let relation = |item: &Item| relations.get(item).copied().unwrap_or_default();
    let used = edges
        .iter()
        .filter(|(from, to, _)| relation(from).uses > 0 && is_new(to));
    let users = edges
        .iter()
        .filter(|(from, to, _)| relation(to).used_by > 0 && is_new(from));
    used.map(|&(_, to, _)| (to, Side::Used))
        .chain(users.map(|&(from, ..)| (from, Side::Users)))
        .collect()
}

/// Items of each band with the same users and the same uses.
fn alike(bands: &[Band], edges: &[Edge]) -> Vec<Vec<Item>> {
    let mut linked: BTreeMap<Item, [BTreeSet<Item>; 2]> = BTreeMap::new();
    for &(from, to, _) in edges {
        linked.entry(from).or_default()[0].insert(to);
        linked.entry(to).or_default()[1].insert(from);
    }
    let mut alike = Vec::new();
    for band in bands {
        let mut sets: BTreeMap<Option<&[BTreeSet<Item>; 2]>, Vec<Item>> = BTreeMap::new();
        for &item in &band.items {
            sets.entry(linked.get(&item)).or_default().push(item);
        }
        alike.extend(sets.into_values());
    }
    alike
}

/// Fewer items than this stay as they are: a group hides their names.
const LEAST_GROUP: usize = 4;

/// The same board with a single box in the place of the items that are alike, except for those of
/// the groups that are `open`, by their first item. `None` if nothing changes.
///
/// It is for a board that does not fit the stage, and so it depends neither on the focus nor on
/// its links.
#[must_use]
pub fn grouped(board: &Board, open: &BTreeMap<Item, bool>) -> Option<Board> {
    let groups = board.alike.iter().filter(|group| {
        group.len() >= LEAST_GROUP && !group.iter().any(|item| open.contains_key(item))
    });
    let groups: BTreeMap<Item, Vec<Item>> = groups.map(|group| (group[0], group.clone())).collect();
    if groups.is_empty() {
        return None;
    }
    let first_of: BTreeMap<Item, Item> = groups
        .iter()
        .flat_map(|(&first, group)| group.iter().map(move |&item| (item, first)))
        .collect();
    let owner = |item: Item| first_of.get(&item).copied().unwrap_or(item);
    let mut board = board.clone();
    for band in &mut board.bands {
        band.items.retain(|&item| owner(item) == item);
    }
    let mut relations: BTreeMap<Item, Relation> = BTreeMap::new();
    for (&item, relation) in &board.relations {
        let whole = relations.entry(owner(item)).or_default();
        whole.uses += relation.uses;
        whole.used_by += relation.used_by;
        whole.cyclic |= relation.cyclic;
    }
    let focus = owner(board.focus);
    // The links of a group are those of each one of its items.
    relations.remove(&focus);
    let near = board
        .near
        .into_iter()
        .map(|(item, side)| (owner(item), side));
    Some(Board {
        near: near
            .filter(|(item, _)| !relations.contains_key(item))
            .collect(),
        relations,
        focus,
        groups,
        ..board
    })
}

/// Strength of each link of the focus, next to its strongest one. With few imports in all of
/// them there is nothing to tell apart.
#[must_use]
pub fn weight(board: &Board, relation: Relation) -> Weight {
    let imports = |relation: &Relation| relation.uses + relation.used_by;
    let strongest = board.relations.values().map(imports).max();
    let strongest = strongest.unwrap_or_default();
    match imports(&relation) {
        own if strongest >= 5 && own * 2 >= strongest => Weight::Strong,
        own if strongest >= 10 && own * 10 <= strongest => Weight::Weak,
        _ => Weight::Normal,
    }
}

/// The module map: one band per layer.
#[must_use]
pub fn map(project: &Project, focus: ModuleId) -> Board {
    let layering = &project.layering;
    let named = |layer: &Vec<ModuleId>| layer.iter().copied().map(Item::Module).collect();
    let bands = layers(layering.layers.iter().map(named).collect(), &layering.names);
    let edges = layering.links.iter();
    let edges: Vec<Edge> = edges
        .map(|link| (Item::Module(link.from), Item::Module(link.to), link.weight))
        .collect();
    let mut relations = relations_of(&edges, Item::Module(focus));
    for (item, relation) in &mut relations {
        relation.cyclic =
            matches!(*item, Item::Module(module) if same_cycle(project, focus, module));
    }
    Board {
        near: near(&edges, Item::Module(focus), &relations),
        alike: alike(&bands, &edges),
        bands,
        focus: Item::Module(focus),
        relations,
        outside: None,
        groups: BTreeMap::new(),
        container: None,
        hub: None,
        has_tabs: false,
    }
}

fn relations_of(edges: &[Edge], focus: Item) -> BTreeMap<Item, Relation> {
    let mut relations: BTreeMap<Item, Relation> = BTreeMap::new();
    for &(from, to, weight) in edges {
        if from == focus {
            relations.entry(to).or_default().uses += weight;
        } else if to == focus {
            relations.entry(from).or_default().used_by += weight;
        }
    }
    relations
}

/// Inside a module: who uses it, its folders and what it uses. A module on both
/// sides appears only on top.
#[must_use]
pub fn module(project: &Project, module: ModuleId, focus: Item) -> Board {
    let links = query::module_links(project, module);
    let named = |link: &Link<ModuleId>| Item::Module(link.to);
    let users: Vec<Item> = links.used_by.iter().map(named).collect();
    let used: Vec<Item> = links.uses.iter().map(named).collect();
    let used: Vec<Item> = used
        .into_iter()
        .filter(|item| !users.contains(item))
        .collect();
    let folders = module_folders(project, module);

    // Everything between the folders of the module, and from them to the others.
    let mut edges: Vec<Edge> = Vec::new();
    let mut all: BTreeMap<Item, BTreeMap<Item, Relation>> = BTreeMap::new();
    for &folder in &folders {
        let relations = folder_relations(project, module, folder);
        let own = Item::Folder(folder);
        for (&other, relation) in &relations {
            if relation.uses > 0 {
                edges.push((own, other, relation.uses));
            }
            // Between two folders, the other one says it.
            if relation.used_by > 0 && matches!(other, Item::Module(_)) {
                edges.push((other, own, relation.used_by));
            }
        }
        all.insert(own, relations);
    }
    let relations = match focus {
        Item::Folder(_) => all.remove(&focus).unwrap_or_default(),
        // Seen from the neighbor, each folder relates to it the other way around.
        Item::Module(_) => all
            .iter()
            .filter_map(|(&folder, relations)| {
                let relation = relations.get(&focus)?;
                Some((
                    folder,
                    Relation {
                        uses: relation.used_by,
                        used_by: relation.uses,
                        ..*relation
                    },
                ))
            })
            .collect(),
        Item::File(_) => BTreeMap::new(),
    };
    // Those with a single import say little one by one.
    let single = |links: &[Link<ModuleId>], shown: &[Item]| -> Vec<Item> {
        let links = links.iter().filter(|link| link.weight == 1).map(named);
        links.filter(|item| shown.contains(item)).collect()
    };
    Board {
        near: near(&edges, focus, &relations),
        alike: vec![single(&links.used_by, &users), single(&links.uses, &used)],
        bands: vec![
            Band::new("Used by", users),
            Band::new("Inside", folders.into_iter().map(Item::Folder).collect()),
            Band::new("Uses", used),
        ],
        focus,
        relations,
        outside: None,
        groups: BTreeMap::new(),
        container: None,
        hub: None,
        has_tabs: false,
    }
}

/// The graph of a folder: the folder itself, to go up, its subfolders and files in layers
/// and, at the end, those without a link to the others. The links of the focus to the
/// outside of the folder are only counted.
#[must_use]
pub fn folder(project: &Project, folder: FolderId, focus: Item) -> Board {
    let graph = query::folder_graph(project, folder);
    let container = Item::Folder(folder);
    let items = |parts: Vec<Part>| -> Vec<Item> { parts.into_iter().map(Item::from).collect() };
    let edges = graph.links.iter();
    let edges: Vec<Edge> = edges
        .map(|link| (Item::from(link.from), Item::from(link.to), link.weight))
        .collect();
    let mut relations = relations_of(&edges, focus);
    let cycles: Vec<Vec<Item>> = graph.cycles.into_iter().map(items).collect();
    for (item, relation) in &mut relations {
        relation.cyclic = cycles
            .iter()
            .any(|cycle| cycle.contains(item) && cycle.contains(&focus));
    }
    let near = near(&edges, focus, &relations);

    let has_layers = !graph.layers.is_empty();
    let layers = layers(graph.layers.into_iter().map(items).collect(), &[]);
    let apart = Band::new("Apart", items(graph.apart));
    // When nothing is linked, the files are all there is to see.
    let mut alike = if has_layers {
        alike(&layers, &edges)
    } else {
        Vec::new()
    };
    if has_layers {
        alike.push(apart.items.clone());
    }

    let outside = graph.outside.iter();
    let mut outside = outside.filter(|(part, _)| Item::from(**part) == focus);
    let outside = outside.next().map(|(_, &counts)| counts);

    let mut bands = vec![Band::new("Folder", vec![container])];
    bands.extend(layers);
    if !apart.items.is_empty() {
        bands.push(apart);
    }
    Board {
        bands,
        focus,
        relations,
        near,
        alike,
        outside,
        groups: BTreeMap::new(),
        container: Some(container),
        hub: None,
        has_tabs: true,
    }
}

/// Every file that imports `file`, the file itself and everything it imports. A file on
/// both sides appears only on top.
#[must_use]
pub fn imports(project: &Project, file: FileId, focus: Item) -> Board {
    let neighbors = query::neighbors(project, file);
    let mut relations: BTreeMap<Item, Relation> = BTreeMap::new();
    for &other in neighbors.importers {
        relations.entry(Item::File(other)).or_default().used_by = 1;
    }
    for &other in neighbors.imports {
        relations.entry(Item::File(other)).or_default().uses = 1;
    }
    let nesting = query::nesting(project);
    for (item, relation) in &mut relations {
        // A module and what is inside of it use each other, and are the same subject.
        let is_nested = matches!(*item, Item::File(other)
            if nesting.is_inside(file, other) || nesting.is_inside(other, file));
        relation.cyclic = relation.uses > 0 && relation.used_by > 0 && !is_nested;
    }
    let imports = neighbors.imports.iter();
    let imports = imports.filter(|other| neighbors.importers.binary_search(other).is_err());
    let importers = neighbors.importers.iter();
    Board {
        bands: vec![
            Band::new("Used by", importers.copied().map(Item::File).collect()),
            Band::new("File", vec![Item::File(file)]),
            Band::new("Imports", imports.copied().map(Item::File).collect()),
        ],
        focus,
        relations,
        // Everything here is linked to the file, and this screen shows all of it.
        near: BTreeMap::new(),
        alike: Vec::new(),
        outside: None,
        groups: BTreeMap::new(),
        container: None,
        hub: Some(Item::File(file)),
        has_tabs: true,
    }
}

/// Part of a folder with the most links: where its graph starts.
#[must_use]
pub fn busiest_part(project: &Project, folder: FolderId) -> Item {
    let graph = query::folder_graph(project, folder);
    let mut counts: BTreeMap<Part, usize> = BTreeMap::new();
    for part in graph.links.iter().flat_map(|link| [link.from, link.to]) {
        *counts.entry(part).or_default() += 1;
    }
    let busiest = counts
        .into_iter()
        .rev() // On a tie, `max_by_key` keeps the last one.
        .max_by_key(|&(_, count)| count)
        .map(|(part, _)| part);
    busiest
        .or(graph.apart.first().copied())
        .map_or(Item::Folder(folder), Item::from)
}

/// Folders shown inside a module, never empty. First the one with the loose files,
/// if there are any, then its subfolders. Folders that only lead to another one,
/// such as a lonely `src`, are skipped.
#[must_use]
pub fn module_folders(project: &Project, module: ModuleId) -> Vec<FolderId> {
    let top = &project.folders[top_folder(project, module).0 as usize];
    let loose = (!top.files.is_empty()).then_some(top.id);
    loose
        .into_iter()
        .chain(top.folders.iter().copied())
        .collect()
}

/// The folder whose box stands only for its loose files.
#[must_use]
pub fn top_folder(project: &Project, module: ModuleId) -> FolderId {
    let mut top = &project.folders[project.modules[module.0 as usize].root.0 as usize];
    while let ([], [only]) = (top.files.as_slice(), top.folders.as_slice()) {
        top = &project.folders[only.0 as usize];
    }
    top.id
}

/// Items a box stands for: the item itself or, in a group, all of them.
#[must_use]
pub fn members(board: &Board, item: Item) -> &[Item] {
    let group = board.groups.get(&item).map(Vec::as_slice);
    group.unwrap_or_else(|| {
        let items = board.bands.iter().flat_map(|band| &band.items);
        let mut items = items.filter(|other| **other == item);
        items.next().map_or(&[], std::slice::from_ref)
    })
}

/// Files a box stands for.
#[must_use]
pub fn files_of(project: &Project, board: &Board, item: Item) -> Vec<FileId> {
    let members = members(board, item).iter();
    members.flat_map(|&member| files(project, member)).collect()
}

/// Files an item stands for.
#[must_use]
pub fn files(project: &Project, item: Item) -> Vec<FileId> {
    match item {
        Item::Module(module) => {
            query::files_under(project, project.modules[module.0 as usize].root)
        }
        Item::File(file) => vec![file],
        Item::Folder(folder) => {
            let data = &project.folders[folder.0 as usize];
            if top_folder(project, data.module) == folder {
                data.files.clone()
            } else {
                query::files_under(project, folder)
            }
        }
    }
}

/// Module with the most neighbors: where the map starts.
#[must_use]
pub fn busiest_module(project: &Project) -> Option<ModuleId> {
    project
        .modules
        .iter()
        .rev() // On a tie, `max_by_key` keeps the last one.
        .max_by_key(|module| {
            let links = query::module_links(project, module.id);
            links.uses.len() + links.used_by.len()
        })
        .map(|module| module.id)
}

/// Whether the module is part of any cycle.
#[must_use]
pub fn in_cycle(project: &Project, module: ModuleId) -> bool {
    same_cycle(project, module, module)
}

fn same_cycle(project: &Project, a: ModuleId, b: ModuleId) -> bool {
    project
        .layering
        .cycles
        .iter()
        .any(|cycle| cycle.contains(&a) && cycle.contains(&b))
}

fn folder_relations(
    project: &Project,
    module: ModuleId,
    folder: FolderId,
) -> BTreeMap<Item, Relation> {
    let links = if folder == top_folder(project, module) {
        query::loose_links(project, folder)
    } else {
        query::folder_links(project, folder)
    };
    let inside = if folder == top_folder(project, module) {
        project.folders[folder.0 as usize].files.clone()
    } else {
        query::files_under(project, folder)
    };
    let mut relations = relations(links, |folder| {
        match project.folders[folder.0 as usize].module {
            other if other != module => Item::Module(other),
            _ => Item::Folder(folder),
        }
    });
    for (item, relation) in &mut relations {
        relation.cyclic = relation.uses > 0
            && relation.used_by > 0
            && !query::is_nested(project, &inside, &files(project, *item));
    }
    relations
}

fn relations<T>(links: Links<T>, item: impl Fn(T) -> Item) -> BTreeMap<Item, Relation> {
    let mut relations: BTreeMap<Item, Relation> = BTreeMap::new();
    for link in links.uses {
        relations.entry(item(link.to)).or_default().uses += link.weight;
    }
    for link in links.used_by {
        relations.entry(item(link.to)).or_default().used_by += link.weight;
    }
    relations
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_of_layers_fit_beside_the_graph() {
        assert_eq!(layer_label(2, 2, 7), "2 of 7");
        assert_eq!(layer_label(6, 6, 16), "6 of 16");
        assert_eq!(layer_label(13, 13, 16), "13/16");
        assert_eq!(layer_label(2, 4, 7), "2–4/7");
        assert_eq!(layer_label(10, 12, 16), "10–12");
        assert_eq!(layer_label(100, 112, 160), "100–112");
    }
}
