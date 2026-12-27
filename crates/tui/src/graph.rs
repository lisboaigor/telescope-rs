//! Where the boxes and cards of the current screen go. Moving the focus, scrolling and drawing
//! need the same places.

use ratatui::layout::{Position, Size};
use telescope_rs_core::model::Project;
use telescope_rs_core::query::{self, SymbolGroup};

use crate::board::{self, Board, Item};
use crate::canvas::width;
use crate::layout::{self, Cards, Zoom};
use crate::state::{App, Screen};
use crate::{files, names, windows};

/// Boxes of the current screen, if it is made of them.
#[must_use]
pub fn board_of(project: &Project, screen: &Screen) -> Option<Board> {
    match *screen {
        Screen::Map { module } => Some(board::map(project, module)),
        Screen::Module { module, focus } => Some(board::module(project, module, focus)),
        Screen::Folders { folder, focus } => Some(board::folder(project, folder, focus)),
        Screen::Imports { file, focus } => Some(board::imports(project, file, focus)),
        _ => None,
    }
}

/// The boxes of the current screen as they are drawn, and where. If they do not fit the stage,
/// those that are alike share one, except for the groups the user opened.
#[must_use]
pub fn drawn(app: &App) -> Option<(Board, layout::Layout)> {
    let project = app.project.as_ref()?;
    let board = board_of(project, &app.screen)?;
    let stage = windows::stage(app).as_size();
    let layout = place(project, &board, stage, app.zoom);
    if layout.height <= board::room(&board, stage).height {
        return Some((board, layout));
    }
    Some(match board::grouped(&board, &app.opened) {
        Some(board) => {
            let layout = place(project, &board, stage, app.zoom);
            (board, layout)
        }
        None => (board, layout),
    })
}

/// The items of the group in focus. `None` if the focus is on a single item.
#[must_use]
pub fn group_in_focus(app: &App) -> Option<Vec<Item>> {
    let project = app.project.as_ref()?;
    // Most boards have nothing to group, and that is quick to know.
    let board = board_of(project, &app.screen)?;
    let owner = board
        .alike
        .iter()
        .find(|group| group.contains(&board.focus));
    owner.filter(|group| group.len() > 1)?;
    let (mut board, _) = drawn(app)?;
    board.groups.remove(&board.focus)
}

/// The box at a point of the drawing, and whether the focus is on it.
#[must_use]
pub fn box_at(app: &App, point: Position) -> Option<(Item, bool)> {
    let (board, layout) = drawn(app)?;
    let mut boxes = layout.boxes.iter();
    let item = boxes.find(|placed| placed.area.contains(point))?.item;
    Some((item, item == board.focus))
}

/// The symbol at a point of the drawing of the contents.
#[must_use]
pub fn symbol_at(app: &App, point: Position) -> Option<usize> {
    let plan = plan(app, windows::stage(app).width.saturating_sub(2))?;
    let mut cards = plan
        .groups
        .iter()
        .zip(&plan.cards.places)
        .zip(&plan.cards.heads);
    let ((group, place), head) = cards.find(|((_, place), _)| place.contains(point))?;
    match point.y.checked_sub(place.y + head) {
        None => Some(group.head),
        // The first one is the line from the card to its members.
        Some(row) => {
            let member = group.members.get(usize::from(row).checked_sub(1)?)?;
            Some(member.symbol)
        }
    }
}

/// Position of the boxes of `board` on a stage of size `stage`. See [`windows::stage`].
#[must_use]
pub fn place(project: &Project, board: &Board, stage: Size, zoom: Zoom) -> layout::Layout {
    let name = |item| names::card(project, board, item);
    layout::place(board, name, zoom, board::room(board, stage))
}

/// Where the cards of the file go.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Symbols of each card.
    pub groups: Vec<SymbolGroup>,
    /// Places.
    pub cards: Cards,
    /// Card and row in focus.
    pub focus: Option<(usize, usize)>,
    /// Row of the focus in the whole drawing.
    pub middle: u16,
}

/// Places the cards in `width_of_body` cells. `None` without symbols to show.
#[must_use]
pub fn plan(app: &App, width_of_body: u16) -> Option<Plan> {
    let Screen::Contents { symbol } = app.screen else {
        return None;
    };
    let outline = app.outlines.get(&symbol.file)?;
    if outline.symbols.is_empty() {
        return None;
    }
    let project = app.project.as_ref()?;
    let language = project.files[symbol.file.0 as usize].language;
    let groups = query::symbol_groups(outline);
    let text = |index: usize| {
        let symbol = &outline.symbols[index];
        names::symbol(&symbol.name, symbol.kind)
    };
    let member = |index: usize| {
        let symbol = &outline.symbols[index];
        names::member(&project.languages, &symbol.name, symbol.kind, language)
    };
    let sizes: Vec<(String, usize, u16)> = groups
        .iter()
        .map(|group| {
            let members = group.members.iter().map(|other| {
                // The branch before the name.
                width(&member(other.symbol)) + 2 * other.depth as u16 + 2
            });
            let longest = members.max().unwrap_or_default();
            (text(group.head), group.members.len(), longest)
        })
        .collect();
    let cards = layout::cards(&sizes, width_of_body);
    let focus = files::locate(&groups, symbol.index);
    let middle = focus.map_or(0, |(group, row)| {
        let place = cards.places[group];
        let head = cards.heads[group];
        match row {
            // With the file in sight when it fits.
            0 => place.y + head / 2,
            row => place.y + head + row as u16,
        }
    });
    Some(Plan {
        groups,
        cards,
        focus,
        middle,
    })
}
