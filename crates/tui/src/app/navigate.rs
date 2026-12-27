//! Moving and entering on the screens of a file.

use telescope_rs_core::model::{Project, SymbolRef, SymbolTarget};
use telescope_rs_core::query;

use super::{contents, imports, land, notify, open, relation_columns, step, walk};
use crate::action::Direction;
use crate::files;
use crate::state::{App, ColumnFocus, Screen};

/// The screen after moving the focus. `None` if there is nowhere to go.
pub(super) fn moved(app: &App, project: &Project, direction: Direction) -> Option<Screen> {
    match app.screen {
        Screen::Loading
        | Screen::Map { .. }
        | Screen::Module { .. }
        | Screen::Folders { .. }
        | Screen::Imports { .. } => None,
        Screen::Contents { mut symbol } => {
            let groups = query::symbol_groups(app.outlines.get(&symbol.file)?);
            symbol.index = match direction {
                Direction::Up | Direction::Down => next_symbol(&groups, symbol.index, direction)?,
                Direction::Left | Direction::Right => {
                    let (current, _) = files::locate(&groups, symbol.index)?;
                    let head = groups.get(current)?.head;
                    step(
                        &groups,
                        |group| group.head == head,
                        direction == Direction::Right,
                    )?
                    .head
                }
            };
            Some(Screen::Contents { symbol })
        }
        Screen::FileColumns { mut file, focus } => {
            let neighbors = query::neighbors(project, file);
            let sides = [neighbors.importers.len(), neighbors.imports.len()];
            let mut focus = focus;
            match (focus, direction) {
                (ColumnFocus::Middle, Direction::Up | Direction::Down) => {
                    let folder = project.files[file.0 as usize].folder;
                    let files = &project.folders[folder.0 as usize].files;
                    let position = files.iter().position(|&other| other == file)?;
                    file = files[walk(position, files.len(), direction)];
                }
                _ => focus = move_columns(focus, sides, direction),
            }
            Some(Screen::FileColumns { file, focus })
        }
        Screen::RelationColumns { mut symbol, focus } => {
            let sides = app
                .relations
                .get(&symbol)
                .map_or([0, 0], |relations| files::sides(relations).map(<[_]>::len));
            let mut focus = focus;
            match (focus, direction) {
                (ColumnFocus::Middle, Direction::Up | Direction::Down) => {
                    let groups = query::symbol_groups(app.outlines.get(&symbol.file)?);
                    symbol.index = next_symbol(&groups, symbol.index, direction)?;
                }
                _ => focus = move_columns(focus, sides, direction),
            }
            Some(Screen::RelationColumns { symbol, focus })
        }
    }
}

fn next_symbol(
    groups: &[query::SymbolGroup],
    symbol: usize,
    direction: Direction,
) -> Option<usize> {
    let order = files::symbol_order(groups);
    let position = order.iter().position(|&other| other == symbol)?;
    order.get(walk(position, order.len(), direction)).copied()
}

/// `sides` are how many rows the left and right columns have. An empty one is skipped.
fn move_columns(focus: ColumnFocus, sides: [usize; 2], direction: Direction) -> ColumnFocus {
    let [left, right] = sides;
    match (focus, direction) {
        (ColumnFocus::Left(row), Direction::Up | Direction::Down) => {
            ColumnFocus::Left(walk(row, left, direction))
        }
        (ColumnFocus::Right(row), Direction::Up | Direction::Down) => {
            ColumnFocus::Right(walk(row, right, direction))
        }
        (ColumnFocus::Middle, Direction::Left) if left > 0 => ColumnFocus::Left(0),
        (ColumnFocus::Middle, Direction::Right) if right > 0 => ColumnFocus::Right(0),
        (ColumnFocus::Left(_), Direction::Right) | (ColumnFocus::Right(_), Direction::Left) => {
            ColumnFocus::Middle
        }
        _ => focus,
    }
}

/// `Enter` on the screens of a file.
pub(super) fn entered(app: App, project: &Project) -> App {
    match app.screen {
        Screen::Loading
        | Screen::Map { .. }
        | Screen::Module { .. }
        | Screen::Folders { .. }
        | Screen::Imports { .. } => app,
        Screen::Contents { symbol } => {
            if app.outlines.contains_key(&symbol.file) {
                open(app, relation_columns(symbol))
            } else {
                app
            }
        }
        Screen::FileColumns { file, focus } => {
            let neighbors = query::neighbors(project, file);
            let target = match focus {
                ColumnFocus::Middle => return open(app, imports(file)),
                ColumnFocus::Left(row) => neighbors.importers.get(row),
                ColumnFocus::Right(row) => neighbors.imports.get(row),
            };
            match target {
                Some(&file) => open(
                    app,
                    Screen::FileColumns {
                        file,
                        focus: ColumnFocus::Middle,
                    },
                ),
                None => app,
            }
        }
        Screen::RelationColumns { symbol, focus } => match target(&app, symbol, focus) {
            Some(target) => follow(app, &target),
            None => app,
        },
    }
}

/// The other side of a link of a symbol, on the row of one of its columns.
pub(super) fn target(app: &App, symbol: SymbolRef, side: ColumnFocus) -> Option<SymbolTarget> {
    let [left, right] = files::sides(app.relations.get(&symbol)?);
    let target = match side {
        ColumnFocus::Middle => None,
        ColumnFocus::Left(row) => left.get(row),
        ColumnFocus::Right(row) => right.get(row),
    };
    target.cloned()
}

/// Goes to the other side of a link, whose symbols may not be known yet.
pub(super) fn follow(app: App, target: &SymbolTarget) -> App {
    let Some(file) = target.file else {
        let path = target.location.path.display();
        return notify(app, format!("outside the project: {path}"));
    };
    let Screen::Contents { symbol } = contents(file) else {
        return app;
    };
    let app = App {
        jump: Some((file, target.location.line)),
        ..app
    };
    land(open(app, relation_columns(symbol)))
}
