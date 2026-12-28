//! Where the cards of the contents of a file go. Clicking, scrolling and drawing need the same
//! places.

use ratatui::layout::Position;
use telescope_rs_core::query::{self, SymbolGroup};

use crate::canvas::width;
use crate::layout::{self, Cards};
use crate::state::{App, Screen};
use crate::{files, names, windows};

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
