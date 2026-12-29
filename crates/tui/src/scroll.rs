//! How much of a drawing taller than the screen is in sight. It follows the focus, and the
//! user may look around without moving it.

use ratatui::layout::{Margin, Position, Rect};

use crate::layout::{Extent, centered};
use crate::state::{App, Screen};
use crate::{axis, cards, graph, windows};

/// Extent of what is on the screen. `None` on the screens that follow the focus by themselves.
#[must_use]
pub fn extent(app: &App) -> Option<Extent> {
    if let Some(graph) = graph::graph(app) {
        return Some(graph.extent());
    }
    if let Some(extent) = axis::extent(app) {
        return Some(extent);
    }
    let stage = windows::stage(app);
    let plan = cards::plan(app, stage.width.saturating_sub(2))?;
    let visible = stage.height.saturating_sub(4);
    Some(Extent {
        height: plan.cards.height,
        visible,
        start: centered(plan.middle, plan.cards.height, visible),
    })
}

/// Room of the cards or of the columns: the stage without its corners and the tabs.
#[must_use]
pub fn body(app: &App) -> Rect {
    let area = windows::stage(app).inner(Margin::new(1, 1));
    // The tabs and an empty row.
    let tabs = match app.screen {
        Screen::FileColumns { .. } | Screen::Contents { .. } => 2,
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
