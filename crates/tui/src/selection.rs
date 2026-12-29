//! What is in focus, whatever the screen.

use std::path::PathBuf;

use telescope_rs_core::model::{FileId, FolderId, Project};
use telescope_rs_core::query::{self, Hit, LevelId, Levels, Neighbor, Place, Side};

use crate::files;
use crate::state::{App, ColumnFocus, Pin, Screen};

/// Where a name on the screen leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// Inside of a level.
    Open(LevelId),
    /// A level, among what is beside it.
    Level(LevelId),
    /// A module, folder or file.
    Place(Hit),
    /// Everything that imports the file and that it imports.
    Imports(FileId),
    /// The other side of a link of the symbol on the screen or, in the middle, all of its links.
    Relation(ColumnFocus),
}

/// The focus of the screen of a level: what is in focus, where the keys are, and the pin.
#[must_use]
pub fn on_level(app: &App) -> Option<(&Levels, LevelId, ColumnFocus, Option<Pin>)> {
    match app.screen {
        Screen::Level { focus, at, pin } => Some((app.levels.as_deref()?, focus, at, pin)),
        _ => None,
    }
}

/// Whether the open level is shown as a graph: the user asked for it.
#[must_use]
pub fn is_graph(app: &App) -> bool {
    app.graph && on_level(app).is_some()
}

/// Everything linked to `focus` on one side: first what is in the same level, and then the rest.
/// In each part, from the strongest link to the weakest.
#[must_use]
pub fn linked(levels: &Levels, focus: LevelId, side: Side) -> Vec<Neighbor> {
    let open = levels.get(focus).parent;
    let mut linked = levels.linked(focus, side);
    linked.sort_by_key(|neighbor| levels.get(neighbor.level).parent != open);
    linked
}

/// The side of the focus where the keys are, and the row there.
#[must_use]
pub const fn side_of(at: ColumnFocus) -> Option<(Side, usize)> {
    match at {
        ColumnFocus::Left(row) => Some((Side::Users, row)),
        ColumnFocus::Middle => None,
        ColumnFocus::Right(row) => Some((Side::Used, row)),
    }
}

/// What the keys act on: the focus or, on one of its sides, the other end of the link.
#[must_use]
pub fn subject(app: &App) -> Option<LevelId> {
    let (levels, focus, at, _) = on_level(app)?;
    let linked = side_of(at).and_then(|(side, row)| {
        let linked = linked(levels, focus, side);
        linked.get(row).map(|neighbor| neighbor.level)
    });
    Some(linked.unwrap_or(focus))
}

/// The focused module, folder or file. `None` on an area.
#[must_use]
pub fn focused(app: &App, project: &Project) -> Option<Hit> {
    match app.screen {
        Screen::Loading => None,
        Screen::Level { .. } => hit(app, subject(app)?),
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
            current_file(app).map(Hit::File)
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
            Some(query::top_folder(project, module))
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

/// The module, folder or file of a level.
fn hit(app: &App, level: LevelId) -> Option<Hit> {
    match app.levels.as_ref()?.get(level).place {
        Place::Module(module) => Some(Hit::Module(module)),
        Place::Folder(folder) => Some(Hit::Folder(folder)),
        Place::File(file) => Some(Hit::File(file)),
        Place::Project | Place::Area => None,
    }
}

/// The level of what is in focus.
#[must_use]
pub fn level(app: &App) -> Option<LevelId> {
    subject(app).or_else(|| {
        let levels = app.levels.as_ref()?;
        current_file(app).map(|file| levels.of(Hit::File(file)))
    })
}

/// File the screen is about. `None` if it is not about one.
#[must_use]
pub fn current_file(app: &App) -> Option<FileId> {
    match app.screen {
        Screen::Loading => None,
        Screen::Level { .. } => match hit(app, subject(app)?)? {
            Hit::File(file) => Some(file),
            Hit::Module(_) | Hit::Folder(_) => None,
        },
        Screen::FileColumns { file, .. } => Some(file),
        Screen::Contents { symbol } | Screen::RelationColumns { symbol, .. } => Some(symbol.file),
    }
}
