//! What is in focus, whatever the screen.

use std::path::PathBuf;

use telescope_rs_core::model::{FileId, FolderId, Project};
use telescope_rs_core::query::{self, Hit, Part};

use crate::board::{self, Item};
use crate::files;
use crate::state::{App, ColumnFocus, Screen};

/// Where a name on the screen leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// The map.
    Map,
    /// A module, folder or file.
    Place(Hit),
    /// Everything that imports the file and that it imports.
    Imports(FileId),
    /// The other side of a link of the symbol on the screen or, in the middle, all of its links.
    Relation(ColumnFocus),
}

/// The focused module, folder or file. `None` on a group of them.
#[must_use]
pub fn focused(app: &App, project: &Project) -> Option<Hit> {
    if app.group.is_some() {
        return None;
    }
    match app.screen {
        Screen::Loading => None,
        Screen::Map { module } => Some(Hit::Module(module)),
        Screen::Module { focus, .. }
        | Screen::Folders { focus, .. }
        | Screen::Imports { focus, .. } => Some(focus.into()),
        Screen::FileColumns { file, focus } => {
            let neighbors = query::neighbors(project, file);
            let other = match focus {
                ColumnFocus::Middle => None,
                ColumnFocus::Left(row) => neighbors.importers.get(row),
                ColumnFocus::Right(row) => neighbors.imports.get(row),
            };
            Some(Hit::File(other.copied().unwrap_or(file)))
        }
        Screen::Contents { .. } | Screen::RelationColumns { .. } => {
            current_file(project, &app.screen).map(Hit::File)
        }
    }
}

/// Files the item stands for.
#[must_use]
pub fn files_of(project: &Project, hit: Hit) -> Vec<FileId> {
    match hit {
        Hit::Module(module) => query::files_under(project, project.modules[module.0 as usize].root),
        Hit::Folder(folder) => query::files_under(project, folder),
        Hit::File(file) => vec![file],
    }
}

/// File in focus, with the absolute path and, on a symbol, its line. A module shows its
/// main file. `None` on a folder and on a module without a main file: see [`folder`].
#[must_use]
pub fn place_of_code(app: &App) -> Option<(PathBuf, Option<u32>)> {
    let project = app.project.as_ref()?;
    match app.screen {
        Screen::Contents { symbol } => {
            if let Some(data) = symbol_at(app, symbol) {
                return Some(data);
            }
        }
        Screen::RelationColumns { symbol, focus } => {
            let target = app.relations.get(&symbol).and_then(|relations| {
                let [left, right] = files::sides(relations);
                match focus {
                    ColumnFocus::Middle => None,
                    ColumnFocus::Left(row) => left.get(row),
                    ColumnFocus::Right(row) => right.get(row),
                }
            });
            let place = target.map(|target| {
                let location = &target.location;
                (project.root.join(&location.path), Some(location.line))
            });
            if let Some(place) = place.or_else(|| symbol_at(app, symbol)) {
                return Some(place);
            }
        }
        _ => {}
    }
    let file = match focused(app, project)? {
        Hit::File(file) => file,
        Hit::Module(module) => project.modules[module.0 as usize].main?,
        // Any file of a folder would be an arbitrary choice.
        Hit::Folder(_) => return None,
    };
    let path = &project.files[file.0 as usize].path;
    Some((project.root.join(path), None))
}

/// The folder in focus, or the one of a module without a main file.
#[must_use]
pub fn folder(app: &App) -> Option<FolderId> {
    let project = app.project.as_ref()?;
    match focused(app, project)? {
        Hit::Folder(folder) => Some(folder),
        Hit::Module(module) if project.modules[module.0 as usize].main.is_none() => {
            Some(board::top_folder(project, module))
        }
        Hit::Module(_) | Hit::File(_) => None,
    }
}

fn symbol_at(
    app: &App,
    symbol: telescope_rs_core::model::SymbolRef,
) -> Option<(PathBuf, Option<u32>)> {
    let root = &app.project.as_ref()?.root;
    let data = app.outlines.get(&symbol.file)?.symbols.get(symbol.index)?;
    let location = &data.location;
    Some((root.join(&location.path), Some(location.line)))
}

/// File the screen is about. For a folder, its first one.
#[must_use]
pub fn current_file(project: &Project, screen: &Screen) -> Option<FileId> {
    match *screen {
        Screen::Loading | Screen::Map { .. } => None,
        Screen::Module { focus, .. } | Screen::Folders { focus, .. } => match focus {
            Item::Folder(folder) => files::first_file(project, Part::Folder(folder)),
            Item::Module(module) => files::first_of_module(project, module),
            Item::File(file) => Some(file),
        },
        Screen::Imports { file, .. } | Screen::FileColumns { file, .. } => Some(file),
        Screen::Contents { symbol } | Screen::RelationColumns { symbol, .. } => Some(symbol.file),
    }
}
