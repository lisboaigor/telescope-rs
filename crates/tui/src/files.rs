//! What the screens of a file show: its folder, its neighbors and its symbols. No
//! positions here: see [`crate::layout`].

use telescope_rs_core::model::{FileId, ModuleId, Outline, Project, Relations, SymbolTarget};
use telescope_rs_core::query::{self, Part, SymbolGroup};
use telescope_rs_core::source::Source;

/// Module of a file.
#[must_use]
pub fn module_of(project: &Project, file: FileId) -> ModuleId {
    let folder = project.files[file.0 as usize].folder;
    project.folders[folder.0 as usize].module
}

/// The file itself or the first one in the folder.
#[must_use]
pub fn first_file(project: &Project, entry: Part) -> Option<FileId> {
    match entry {
        Part::File(file) => Some(file),
        Part::Folder(folder) => {
            let data = &project.folders[folder.0 as usize];
            let loose = data.files.first().copied();
            loose.or_else(|| query::files_under(project, folder).first().copied())
        }
    }
}

/// First file of a module, in path order.
#[must_use]
pub fn first_of_module(project: &Project, module: ModuleId) -> Option<FileId> {
    let root = project.modules[module.0 as usize].root;
    query::files_under(project, root).first().copied()
}

/// Symbols in reading order, as the groups show them.
#[must_use]
pub fn symbol_order(groups: &[SymbolGroup]) -> Vec<usize> {
    groups
        .iter()
        .flat_map(|group| {
            std::iter::once(group.head).chain(group.members.iter().map(|member| member.symbol))
        })
        .collect()
}

/// Group of `symbol` and its position there: 0 is the head.
#[must_use]
pub fn locate(groups: &[SymbolGroup], symbol: usize) -> Option<(usize, usize)> {
    groups.iter().enumerate().find_map(|(index, group)| {
        if group.head == symbol {
            return Some((index, 0));
        }
        let mut members = group.members.iter();
        let position = members.position(|member| member.symbol == symbol)?;
        Some((index, position + 1))
    })
}

/// Symbol at a position of a group: the opposite of [`locate`].
#[must_use]
pub fn symbol_at(group: &SymbolGroup, position: usize) -> usize {
    match position {
        0 => group.head,
        _ => group
            .members
            .get(position - 1)
            .map_or(group.head, |member| member.symbol),
    }
}

/// The symbol whose name is on `line`, or the last one before it.
#[must_use]
pub fn symbol_near(outline: &Outline, line: u32) -> usize {
    outline
        .symbols
        .iter()
        .enumerate()
        .filter(|(_, symbol)| symbol.location.line <= line)
        .max_by_key(|(_, symbol)| symbol.location.line)
        .map_or(0, |(index, _)| index)
}

/// The two sides of a symbol: who points to it and what it points to.
#[must_use]
pub fn sides(relations: &Relations) -> [&[SymbolTarget]; 2] {
    match relations {
        Relations::Calls { callers, callees } => [callers, callees],
        Relations::Implementations(list)
        | Relations::References(list)
        | Relations::Mentions(list) => [list, &[]],
    }
}

/// Last line of what is declared on `line`. Of a field or a variant, `line` itself.
#[must_use]
pub fn last_line(source: &Source, line: usize) -> usize {
    let number = line as u32 + 1;
    let declared = source.outline.iter().find(|other| other.line == number);
    declared.map_or(line, |declared| {
        (declared.last_line.saturating_sub(1) as usize).clamp(line, source.lines.len() - 1)
    })
}
