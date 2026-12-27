//! Questions about a [`Project`]. Pure functions: this is where any UI gets what
//! it shows. If two UIs would need the same computation, it lives here.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub(crate) use nested::module_uses;
pub use nested::{Nesting, file_cycles, is_nested, nesting};
pub use reach::{CycleLink, Impact, by_module, cycle_links, impact, path};
pub use reading::{Library, ReadingList, hidden_coupling, libraries, loose_files, reading_list};
pub use recent::{Recent, recent};
pub use structure::{FolderGraph, Part, PartLink, folder_graph, parts};

mod nested;
mod reach;
mod reading;
mod recent;
mod structure;

use crate::model::{FileId, FolderId, Link, ModuleId, Outline, Project, SymbolKind};

/// Both sides of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Neighbors<'a> {
    /// Who imports the file.
    pub importers: &'a [FileId],
    /// What it imports.
    pub imports: &'a [FileId],
}

/// Both sides of a module or folder, from most to least connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Links<T> {
    /// What it depends on.
    pub uses: Vec<Link<T>>,
    /// What depends on it.
    pub used_by: Vec<Link<T>>,
}

/// Search result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Module.
    Module(ModuleId),
    /// Folder.
    Folder(FolderId),
    /// File.
    File(FileId),
}

/// Neighbors of a file in the import graph.
#[must_use]
pub fn neighbors(project: &Project, file: FileId) -> Neighbors<'_> {
    Neighbors {
        importers: &project.imports.importers[file.0 as usize],
        imports: &project.imports.imports[file.0 as usize],
    }
}

/// Links between a module and the others.
#[must_use]
pub fn module_links(project: &Project, module: ModuleId) -> Links<ModuleId> {
    let files = files_under(project, project.modules[module.0 as usize].root);
    links(project, &files, |other| {
        Some(module_of(project, other)).filter(|&other| other != module)
    })
}

/// Links of a folder, counting its subfolders. A file in another module counts for
/// the root of that module. A file in the same module counts for the outermost
/// folder that has it and does not contain `folder`; if it is loose in a folder
/// above `folder`, it counts for that one.
#[must_use]
pub fn folder_links(project: &Project, folder: FolderId) -> Links<FolderId> {
    folder_links_of(project, folder, &files_under(project, folder), true)
}

/// Links of the files directly in a folder, without its subfolders. They count for
/// the same places as in [`folder_links`], plus the subfolders of `folder`.
#[must_use]
pub fn loose_links(project: &Project, folder: FolderId) -> Links<FolderId> {
    let files = &project.folders[folder.0 as usize].files;
    folder_links_of(project, folder, files, false)
}

/// Every import, without those that are only there because of a Rust `mod name;`: they say where
/// a file is, not that anything of it is used.
pub(crate) fn used_imports(project: &Project) -> impl Iterator<Item = (FileId, FileId)> {
    let graph = &project.imports;
    project.files.iter().flat_map(|file| {
        let declared = &graph.declared[file.id.0 as usize];
        let imports = graph.imports[file.id.0 as usize].iter();
        let used = imports.filter(|import| declared.binary_search(import).is_err());
        used.map(|&import| (file.id, import))
    })
}

/// Commits that touched each of `files`, summed. A commit that touches two of them
/// counts twice: this measures activity, not the number of commits.
#[must_use]
pub fn changes(project: &Project, files: &[FileId]) -> u32 {
    files
        .iter()
        .map(|file| project.files[file.0 as usize].commits)
        .sum()
}

/// Files in a folder, counting its subfolders, in path order.
#[must_use]
pub fn files_under(project: &Project, folder: FolderId) -> Vec<FileId> {
    let mut files = Vec::new();
    let mut pending = vec![folder];
    while let Some(id) = pending.pop() {
        let folder = &project.folders[id.0 as usize];
        files.extend_from_slice(&folder.files);
        pending.extend_from_slice(&folder.folders);
    }
    files.sort_unstable();
    files
}

/// File with this path, absolute or relative to the root.
#[must_use]
pub fn file_at(project: &Project, path: &Path) -> Option<FileId> {
    let relative = path.strip_prefix(&project.root).unwrap_or(path);
    project
        .files
        .binary_search_by(|file| file.path.as_path().cmp(relative))
        .ok()
        .map(|index| project.files[index].id)
}

/// Searches by part of the path, ignoring case. Order: modules, folders, files;
/// within each group, exact name, start of the name, rest of the path. A file also
/// matches exactly without its extension.
#[must_use]
pub fn search(project: &Project, text: &str, limit: usize) -> Vec<Hit> {
    let text = text.to_lowercase();
    if text.is_empty() {
        return Vec::new();
    }
    let modules = project
        .modules
        .iter()
        .filter_map(|module| Some((rank(&module.name, None, &text)?, Hit::Module(module.id))));
    // The root of a module is the module itself.
    let folders = project
        .folders
        .iter()
        .filter(|folder| folder.parent.is_some())
        .filter_map(|folder| Some((rank_path(&folder.path, &text)?, Hit::Folder(folder.id))));
    let files = project
        .files
        .iter()
        .filter_map(|file| Some((rank_path(&file.path, &text)?, Hit::File(file.id))));

    let mut hits: Vec<_> = modules
        .map(|(rank, hit)| ((0, rank), hit))
        .chain(folders.map(|(rank, hit)| ((1, rank), hit)))
        .chain(files.map(|(rank, hit)| ((2, rank), hit)))
        .collect();
    hits.sort_by_key(|(order, _)| *order);
    hits.truncate(limit);
    hits.into_iter().map(|(_, hit)| hit).collect()
}

fn rank_path(path: &Path, text: &str) -> Option<u8> {
    let name = path.file_name()?.to_string_lossy();
    rank(&name, Some(path), text)
}

/// 0 for the exact name, 1 for its start, 2 for anywhere in it or in `path`. `None` if
/// it does not match.
fn rank(name: &str, path: Option<&Path>, text: &str) -> Option<u8> {
    let name = name.to_lowercase();
    let stem = name.split('.').next().unwrap_or_default();
    if name == text || (path.is_some() && stem == text) {
        Some(0)
    } else if name.starts_with(text) {
        Some(1)
    } else {
        let is_inside = name.contains(text)
            || path.is_some_and(|path| path.to_string_lossy().to_lowercase().contains(text));
        is_inside.then_some(2)
    }
}

/// A top-level symbol and what belongs to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolGroup {
    /// Position in [`Outline::symbols`].
    pub head: usize,
    /// Members, in reading order.
    pub members: Vec<Member>,
}

/// A symbol inside another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    /// Position in [`Outline::symbols`].
    pub symbol: usize,
    /// 0 for a direct member.
    pub depth: usize,
}

/// Groups the symbols of a file by top-level symbol. In Rust, the `impl` blocks join
/// the type they are for: the methods of `impl X` are members of `X`, and
/// `impl Trait for X` is a member with its methods below. Without the type in the file,
/// the block stays on its own.
#[must_use]
pub fn symbol_groups(outline: &Outline) -> Vec<SymbolGroup> {
    let symbols = &outline.symbols;
    let mut groups: Vec<SymbolGroup> = symbols
        .iter()
        .enumerate()
        .filter(|(_, symbol)| symbol.parent.is_none())
        .map(|(head, _)| SymbolGroup {
            head,
            members: members(outline, head, 0),
        })
        .collect();

    let types: HashMap<&str, usize> = groups
        .iter()
        .map(|group| group.head)
        .filter(|&head| {
            matches!(
                symbols[head].kind,
                SymbolKind::Struct
                    | SymbolKind::Enum
                    | SymbolKind::TypeAlias
                    | SymbolKind::Interface
            )
        })
        .map(|head| (symbols[head].name.as_str(), head))
        .collect();
    let mut joined: BTreeMap<usize, Vec<Member>> = BTreeMap::new();
    groups.retain(|group| {
        let block = &symbols[group.head];
        if block.kind != SymbolKind::Impl {
            return true;
        }
        let (of_trait, target) = impl_parts(&block.name);
        let Some(&owner) = types.get(target) else {
            return true;
        };
        let owned = joined.entry(owner).or_default();
        if of_trait.is_some() {
            owned.push(Member {
                symbol: group.head,
                depth: 0,
            });
            owned.extend(members(outline, group.head, 1));
        } else {
            owned.extend_from_slice(&group.members);
        }
        false
    });
    for group in &mut groups {
        group
            .members
            .extend(joined.remove(&group.head).unwrap_or_default());
    }
    groups
}

/// Everything below `parent`. The symbols are in pre-order, so it is a single stretch.
fn members(outline: &Outline, parent: usize, depth: usize) -> Vec<Member> {
    let mut depths = HashMap::from([(parent, depth)]);
    let mut members = Vec::new();
    for (symbol, data) in outline.symbols.iter().enumerate().skip(parent + 1) {
        let Some(&depth) = data.parent.and_then(|parent| depths.get(&parent)) else {
            break;
        };
        depths.insert(symbol, depth + 1);
        members.push(Member { symbol, depth });
    }
    members
}

/// Trait and type of an `impl` block, from its name in the outline and without
/// generics or path: `impl<T> fmt::Display for Cart<T>` is `Display` and `Cart`.
#[must_use]
pub fn impl_parts(name: &str) -> (Option<&str>, &str) {
    let rest = name.strip_prefix("impl").unwrap_or(name).trim_start();
    let rest = match rest.strip_prefix('<') {
        Some(_) => &rest[generics_end(rest)..],
        None => rest,
    };
    match rest.split_once(" for ") {
        Some((of_trait, target)) => (Some(short_type(of_trait)), short_type(target)),
        None => (None, short_type(rest)),
    }
}

/// Where the generics that open `text` end.
fn generics_end(text: &str) -> usize {
    let mut depth = 0;
    let mut previous = ' ';
    for (index, char) in text.char_indices() {
        match char {
            '<' => depth += 1,
            // The `>` of `->` closes nothing.
            '>' if previous != '-' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return index + char.len_utf8();
        }
        previous = char;
    }
    text.len()
}

fn short_type(text: &str) -> &str {
    let text = text.trim().trim_start_matches(['&', '!']);
    let name = text.split('<').next().unwrap_or(text);
    name.rsplit("::").next().unwrap_or(name).trim()
}

/// Links of `files`, which are in `folder`. `whole` says that the subfolders are part
/// of this side too.
fn folder_links_of(
    project: &Project,
    folder: FolderId,
    files: &[FileId],
    whole: bool,
) -> Links<FolderId> {
    let module = project.folders[folder.0 as usize].module;
    let above: Vec<FolderId> = ancestors(project, folder).collect();
    links(project, files, |other| {
        let other_module = module_of(project, other);
        if other_module != module {
            return Some(project.modules[other_module.0 as usize].root);
        }
        let own = project.files[other.0 as usize].folder;
        // The outermost folder that does not contain `folder`.
        let outside = ancestors(project, own)
            .take_while(|candidate| !above.contains(candidate))
            .last();
        let is_inside = ancestors(project, own).any(|candidate| candidate == folder);
        match outside {
            Some(_) if is_inside && whole => None,
            None if own == folder => None,
            _ => outside.or(Some(own)),
        }
    })
}

/// Module of a file.
#[must_use]
pub fn module_of(project: &Project, file: FileId) -> ModuleId {
    let folder = project.files[file.0 as usize].folder;
    project.folders[folder.0 as usize].module
}

/// `folder` and the folders above it, up to the module root.
fn ancestors(project: &Project, folder: FolderId) -> impl Iterator<Item = FolderId> {
    std::iter::successors(Some(folder), |id| project.folders[id.0 as usize].parent)
}

/// Links from the strongest to the weakest. Ties stay in id order.
fn heaviest_first<T>(weights: BTreeMap<T, u32>) -> Vec<Link<T>> {
    let mut links: Vec<_> = weights
        .into_iter()
        .map(|(to, weight)| Link { to, weight })
        .collect();
    links.sort_by_key(|link| Reverse(link.weight));
    links
}

/// Sums the links of `files`. `group` says what the file on the other side counts
/// for; `None` if it does not count.
fn links<T: Copy + Ord>(
    project: &Project,
    files: &[FileId],
    group: impl Fn(FileId) -> Option<T>,
) -> Links<T> {
    let side = |edges: &[Vec<FileId>]| {
        let mut weights = BTreeMap::new();
        for to in files
            .iter()
            .flat_map(|file| &edges[file.0 as usize])
            .filter_map(|&other| group(other))
        {
            *weights.entry(to).or_default() += 1;
        }
        heaviest_first(weights)
    };
    Links {
        uses: side(&project.imports.imports),
        used_by: side(&project.imports.importers),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impl_names_are_taken_apart() {
        for (name, expected) in [
            ("impl Cart", (None, "Cart")),
            ("impl<T: Into<Vec<u8>>> Cart<T>", (None, "Cart")),
            ("impl<F: Fn() -> u8> Run for Job<F>", (Some("Run"), "Job")),
            (
                "impl fmt::Display for shop::Cart",
                (Some("Display"), "Cart"),
            ),
            ("impl From<Vec<u8>> for &Cart<'_>", (Some("From"), "Cart")),
        ] {
            assert_eq!(impl_parts(name), expected, "{name}");
        }
    }
}
