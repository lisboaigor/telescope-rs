//! Where the rows of the three-column screens go. Drawing them and clicking on them need the same
//! places.

use ratatui::layout::{Margin, Position, Rect};
use telescope_rs_core::query;

use crate::popup::{List, Spot};
use crate::state::{App, ColumnFocus, Screen};
use crate::{files, windows};

/// Cells between two columns, for the lines.
pub const GAP: u16 = 5;

/// The columns: who uses it, the subject and its neighbors, and what it uses. `counts` are their
/// rows, and `current` is the row of the subject in the middle one.
#[must_use]
pub fn place(area: Rect, counts: [usize; 3], current: usize, focus: ColumnFocus) -> [List; 3] {
    let each = area.width.saturating_sub(2 * GAP) / 3;
    let rows = match focus {
        ColumnFocus::Left(row) => [row, current, 0],
        ColumnFocus::Middle => [0, current, 0],
        ColumnFocus::Right(row) => [0, current, row],
    };
    // The heading, with an empty row on each side.
    let y = area.y + 3;
    let height = area.bottom().saturating_sub(y);
    [0, 1, 2].map(|column| {
        let x = area.x + column as u16 * (each + GAP);
        let area = Rect::new(x, y, each, height);
        List::new(area, counts[column], rows[column])
    })
}

/// What is under the pointer: the column, from 0, and where in it.
#[must_use]
pub fn at(app: &App, pointer: Position) -> Option<(usize, Spot)> {
    let project = app.project.as_ref()?;
    let (counts, current, focus) = match app.screen {
        Screen::FileColumns { file, focus } => {
            let neighbors = query::neighbors(project, file);
            let folder = project.files[file.0 as usize].folder;
            let files = &project.folders[folder.0 as usize].files;
            let counts = [
                neighbors.importers.len(),
                files.len(),
                neighbors.imports.len(),
            ];
            (counts, files.iter().position(|&other| other == file), focus)
        }
        Screen::RelationColumns { symbol, focus } => {
            let groups = query::symbol_groups(app.outlines.get(&symbol.file)?);
            let order = files::symbol_order(&groups);
            let relations = app.relations.get(&symbol);
            let sides = relations.map(|relations| files::sides(relations).map(<[_]>::len));
            let [left, right] = sides.unwrap_or_default();
            let current = order.iter().position(|&index| index == symbol.index);
            ([left, order.len(), right], current, focus)
        }
        _ => return None,
    };
    let area = windows::stage(app).inner(Margin::new(1, 1));
    let columns = place(area, counts, current.unwrap_or(0), focus);
    let mut found = columns.iter().enumerate();
    found.find_map(|(column, list)| Some((column, list.at(pointer)?)))
}
