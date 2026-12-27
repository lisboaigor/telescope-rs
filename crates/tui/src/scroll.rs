//! How much of a drawing taller than the screen is in sight. It follows the focus, and the
//! user may look around without moving it.

use std::cmp::Reverse;

use ratatui::layout::{Margin, Position, Rect};

use crate::board::{self, Board, Item};
use crate::layout::Layout;
use crate::state::{App, Screen};
use crate::{graph, windows};

/// Size of what is drawn, in rows, and of what is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    /// Rows of the whole drawing, with some empty ones at the end if its last part would
    /// start in the middle of a card.
    pub height: u16,
    /// Rows on the screen.
    pub visible: u16,
    /// First row in sight until the user looks around.
    pub start: u16,
}

impl Extent {
    /// First visible row, `moved` rows away from where it starts.
    #[must_use]
    pub fn top(self, moved: i32) -> u16 {
        let last = self.height.saturating_sub(self.visible);
        let top = (i32::from(self.start) + moved).clamp(0, i32::from(last));
        u16::try_from(top).unwrap_or(last)
    }

    /// `moved` after `rows` more, without going past the ends: coming back takes effect at
    /// once.
    #[must_use]
    pub fn moved(self, moved: i32, rows: i32) -> i32 {
        let top = i32::from(self.top(moved)) + rows;
        let last = i32::from(self.height.saturating_sub(self.visible));
        top.clamp(0, last) - i32::from(self.top(0))
    }
}

/// Extent of the graph on the screen. `None` on the screens without one.
#[must_use]
pub fn extent(app: &App) -> Option<Extent> {
    let stage = windows::stage(app);
    if let Some((board, layout)) = graph::drawn(app) {
        let visible = board::room(&board, stage.as_size()).height;
        let height = match last_start(&layout, visible) {
            0 => layout.height,
            last => last + visible,
        };
        return Some(Extent {
            height,
            visible,
            start: start(&board, &layout, visible)?,
        });
    }
    let Screen::Contents { .. } = app.screen else {
        return None;
    };
    let plan = graph::plan(app, stage.width.saturating_sub(2))?;
    Some(Extent {
        height: plan.cards.height,
        visible: stage.height.saturating_sub(4),
        start: centered(
            plan.middle,
            plan.cards.height,
            stage.height.saturating_sub(4),
        ),
    })
}

/// Room of the graph or of the cards: the stage without its corners and the tabs.
#[must_use]
pub fn body(app: &App) -> Rect {
    let area = windows::stage(app).inner(Margin::new(1, 1));
    // The tabs and an empty row.
    let tabs = match app.screen {
        Screen::Imports { .. } | Screen::Folders { .. } | Screen::Contents { .. } => 2,
        _ => 0,
    };
    Rect {
        y: area.y + tabs,
        height: area.height.saturating_sub(tabs),
        ..area
    }
}

/// What the pointer is on, in the whole drawing. `None` out of it.
#[must_use]
pub fn in_drawing(app: &App, pointer: Position) -> Option<Position> {
    let (body, extent) = (body(app), extent(app)?);
    body.contains(pointer).then(|| {
        let row = pointer.y - body.y + extent.top(app.scroll);
        Position::new(pointer.x - body.x, row)
    })
}

/// First row that leaves `middle` in the middle, as far as the drawing goes.
#[must_use]
pub fn centered(middle: u16, height: u16, visible: u16) -> u16 {
    let last = height.saturating_sub(visible);
    middle.saturating_sub(visible / 2).min(last)
}

/// Whether no card is on this row of the drawing.
fn is_between_cards(layout: &Layout, row: u16) -> bool {
    let mut rows = layout.rows.iter().zip(&layout.heights);
    !rows.any(|(&top, &height)| (top..top + height).contains(&row))
}

/// Farthest first row: the end of the drawing is in sight and no card is cut at the top.
fn last_start(layout: &Layout, visible: u16) -> u16 {
    let last = layout.height.saturating_sub(visible);
    if last == 0 {
        return 0;
    }
    (last..layout.height)
        .find(|&row| is_between_cards(layout, row))
        .unwrap_or(last)
}

/// First row in sight: no card is cut there, the focus is always there and, with it, something of both sides of it
/// and as many of the boxes linked to it as possible. Among equals, one that cuts no card at
/// the bottom either, and then the one that leaves the focus closest to the middle.
fn start(board: &Board, layout: &Layout, visible: u16) -> Option<u16> {
    let focus = layout.find(board.focus)?.area;
    let own = centered(focus.y + focus.height / 2, layout.height, visible);
    // Away from the center of the lines, only that center is linked to the focus.
    let hub = board.hub.filter(|hub| *hub != board.focus);
    let is_linked = |item: &Item| match hub {
        Some(hub) => *item == hub,
        None => board.relations.contains_key(item),
    };
    let linked = layout.boxes.iter().filter(|placed| is_linked(&placed.item));
    let linked: Vec<_> = linked.map(|placed| placed.area).collect();
    let in_sight = |start: u16| {
        let end = start + visible;
        let areas = linked.iter();
        let areas = areas.filter(|area| area.y >= start && area.bottom() <= end);
        let sides = [
            areas.clone().any(|area| area.y < focus.y),
            areas.clone().any(|area| area.y > focus.y),
        ];
        (
            sides.into_iter().filter(|side| *side).count(),
            areas.count(),
        )
    };
    let last = last_start(layout, visible);
    // Where the whole focus is in sight, with its line.
    let first = (focus.bottom() + 1).saturating_sub(visible).min(last);
    let latest = focus.y.saturating_sub(1).min(last);
    (first..=latest)
        .filter(|&start| is_between_cards(layout, start))
        .max_by_key(|&start| {
            let is_whole = is_between_cards(layout, start + visible.saturating_sub(1));
            (in_sight(start), is_whole, Reverse(start.abs_diff(own)))
        })
        .or(Some(own))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_around_stops_at_the_ends() {
        let extent = Extent {
            height: 100,
            visible: 20,
            start: 40,
        };
        assert_eq!(extent.top(0), 40);
        assert_eq!(extent.moved(0, 1000), 40);
        assert_eq!(extent.top(extent.moved(0, 1000)), 80);
        assert_eq!(extent.top(extent.moved(extent.moved(0, 1000), -1)), 79);
        let small = Extent {
            height: 5,
            start: 0,
            ..extent
        };
        assert_eq!(small.moved(0, 3), 0);
    }
}
