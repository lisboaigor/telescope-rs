//! What is inside a folder, as a graph: each subfolder and each file is a node, and the
//! imports between them are the edges.

use std::collections::{BTreeMap, HashMap};

use crate::layers;
use crate::model::{FileId, FolderId, Project};

/// Something directly inside a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// Subfolder, with everything below it.
    Folder(FolderId),
    /// File.
    File(FileId),
}

/// An edge: how many imports go from one part to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartLink {
    /// Who imports.
    pub from: Part,
    /// Who is imported.
    pub to: Part,
    /// Number of imports.
    pub weight: u32,
}

/// The parts of a folder in layers: each one above everything it uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderGraph {
    /// Linked parts, from the top layer to the base.
    pub layers: Vec<Vec<Part>>,
    /// Parts without a link to any other of the folder.
    pub apart: Vec<Part>,
    /// Groups of parts that depend on each other.
    pub cycles: Vec<Vec<Part>>,
    /// Edges.
    pub links: Vec<PartLink>,
    /// Imports of each part to the outside of the folder, and from there to it. Only the parts
    /// that have any.
    pub outside: BTreeMap<Part, [u32; 2]>,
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

/// The file outside of a folder that declares the files directly in it, if it has any import from
/// or to the folder besides the declarations.
fn module_file(project: &Project, folder: FolderId) -> Option<FileId> {
    let inside = super::files_under(project, folder);
    let files = &project.folders[folder.0 as usize].files;
    let declares = |file: &FileId| {
        let children = &project.imports.children[file.0 as usize];
        children.iter().any(|child| files.contains(child))
    };
    let mut all = project.files.iter().map(|file| file.id);
    let owner = all.find(|file| inside.binary_search(file).is_err() && declares(file))?;
    let is_linked = super::used_imports(project).any(|(from, to)| {
        (from == owner && inside.binary_search(&to).is_ok())
            || (to == owner && inside.binary_search(&from).is_ok())
    });
    is_linked.then_some(owner)
}

/// The graph of a folder. Imports to or from the outside are only counted, and a Rust `mod name;`
/// is left out. A module and what is inside of it are not a cycle: see [`super::nesting`].
///
/// The file of the module of the folder, as `scan.rs` beside `scan/`, is also a part when it uses
/// something of the folder or is used there: often it is the only link between the files.
#[must_use]
pub fn folder_graph(project: &Project, folder: FolderId) -> FolderGraph {
    let mut parts = parts(project, folder);
    parts.extend(module_file(project, folder).map(Part::File));
    let mut owners: HashMap<FileId, usize> = HashMap::new();
    for (index, part) in parts.iter().enumerate() {
        match *part {
            Part::File(file) => {
                owners.insert(file, index);
            }
            Part::Folder(inner) => owners.extend(
                super::files_under(project, inner)
                    .into_iter()
                    .map(|file| (file, index)),
            ),
        }
    }

    // The folder already shows where a file is: a `mod name;` would only add an edge to each
    // one and, as most of them use something of `crate::`, a false cycle.
    let mut outside: BTreeMap<Part, [u32; 2]> = BTreeMap::new();
    let mut edges: BTreeMap<(usize, usize), Vec<(FileId, FileId)>> = BTreeMap::new();
    for (file, import) in super::used_imports(project) {
        match (owners.get(&file), owners.get(&import)) {
            (Some(&from), Some(&to)) if from != to => {
                edges.entry((from, to)).or_default().push((file, import));
            }
            (Some(&from), None) => outside.entry(parts[from]).or_default()[0] += 1,
            (None, Some(&to)) => outside.entry(parts[to]).or_default()[1] += 1,
            _ => {}
        }
    }

    // Only the linked parts have a layer: the others would all pile up on the top one.
    let is_linked = |index: usize| edges.keys().any(|&(from, to)| from == index || to == index);
    let (linked, apart): (Vec<usize>, Vec<usize>) =
        (0..parts.len()).partition(|&index| is_linked(index));
    let position: HashMap<usize, usize> = linked.iter().copied().zip(0..).collect();
    let mut uses = vec![Vec::new(); linked.len()];
    for (from, to) in super::nested::structural(project, &owners, &edges) {
        uses[position[&from]].push(position[&to]);
    }
    let (layers, cycles) = layers::order(&uses);
    let weights = edges.iter().map(|(&(from, to), pairs)| {
        let edge = (position[&from], position[&to]);
        (edge, pairs.len() as u32)
    });
    let layers = layers::arrange(layers, &weights.collect());
    let named = |groups: Vec<Vec<usize>>| -> Vec<Vec<Part>> {
        let name = |group: Vec<usize>| {
            group
                .into_iter()
                .map(|index| parts[linked[index]])
                .collect()
        };
        groups.into_iter().map(name).collect()
    };
    FolderGraph {
        layers: named(layers),
        cycles: named(cycles),
        apart: apart.into_iter().map(|index| parts[index]).collect(),
        links: edges
            .into_iter()
            .map(|((from, to), pairs)| PartLink {
                from: parts[from],
                to: parts[to],
                weight: pairs.len() as u32,
            })
            .collect(),
        outside,
    }
}
