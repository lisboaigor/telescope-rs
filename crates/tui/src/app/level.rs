//! Moving among the levels of the project: beside the focus, along its links, in and out.

use std::cmp::Reverse;

use ratatui::layout::Position;
use telescope_rs_core::query::{Hit, LevelId, Levels, Place, Side};

use super::{back, contents, notify, open, walk};
use crate::action::Direction;
use crate::axis::{self, Row};
use crate::state::{App, ColumnFocus, Pin, Screen};
use crate::{graph, selection};

/// The level that has `focus`, with the focus on it.
pub(crate) const fn on(focus: LevelId) -> Screen {
    Screen::Level {
        focus,
        at: ColumnFocus::Middle,
        pin: None,
    }
}

/// Where the project opens. `None` if there is nothing in it.
pub(super) fn start(levels: &Levels) -> Option<Screen> {
    levels.busiest(LevelId::PROJECT).map(on)
}

/// Goes to a module, folder or file, among what is beside it.
pub(super) fn go_to(app: App, hit: Hit) -> App {
    match &app.levels {
        Some(levels) => {
            let focus = levels.of(hit);
            open(app, on(focus))
        }
        None => app,
    }
}

/// Opens a level, with the focus on the part the user comes from, if it is there.
pub(super) fn show(app: App, level: LevelId, from: Option<LevelId>) -> App {
    let Some(levels) = app.levels.clone() else {
        return app;
    };
    let pin = selection::on_level(&app).and_then(|(.., pin)| pin);
    let part = from.and_then(|from| levels.part_with(level, from));
    match part.or_else(|| levels.busiest(level)) {
        Some(focus) => open(
            app,
            Screen::Level {
                focus,
                at: ColumnFocus::Middle,
                pin,
            },
        ),
        None => app,
    }
}

const fn at(side: Side, row: usize) -> ColumnFocus {
    match side {
        Side::Users => ColumnFocus::Left(row),
        Side::Used => ColumnFocus::Right(row),
    }
}

/// The arrows. Up and down walk through a list; to the sides are who uses the focus and what it
/// uses.
pub(super) fn moved(app: App, direction: Direction) -> App {
    let Some((levels, focus, now, pin)) = selection::on_level(&app) else {
        return app;
    };
    if let Some(graph) = graph::graph(&app) {
        let screen = Screen::Level {
            focus: graph.beside(direction),
            at: ColumnFocus::Middle,
            pin,
        };
        return App { screen, ..app };
    }
    let towards = match direction {
        Direction::Left => Side::Users,
        Direction::Right => Side::Used,
        Direction::Up | Direction::Down => {
            let (focus, at) = match selection::side_of(now) {
                Some((side, row)) => {
                    let count = selection::linked(levels, focus, side).len();
                    (focus, at(side, walk(row, count, direction)))
                }
                None => (beside(levels, focus, direction), now),
            };
            let screen = Screen::Level { focus, at, pin };
            return App { screen, ..app };
        }
    };
    let next = match selection::side_of(now) {
        Some((side, _)) if side == towards => return enter(app),
        Some(_) => ColumnFocus::Middle,
        None if selection::linked(levels, focus, towards).is_empty() => {
            let notice = match towards {
                Side::Users => "nothing uses it",
                Side::Used => "it uses nothing of the project",
            };
            return notify(app, notice);
        }
        None => at(towards, 0),
    };
    let screen = Screen::Level {
        focus,
        at: next,
        pin,
    };
    App { screen, ..app }
}

fn beside(levels: &Levels, focus: LevelId, direction: Direction) -> LevelId {
    let Some(open) = levels.get(focus).parent else {
        return focus;
    };
    let parts: Vec<LevelId> = levels.order(open).all().collect();
    let position = parts.iter().position(|&part| part == focus);
    let next = walk(position.unwrap_or(0), parts.len(), direction);
    parts.get(next).copied().unwrap_or(focus)
}

/// Goes into the focus or, on one of its sides, follows the link: its other end is the new focus,
/// and where the link comes from stays pinned.
pub(super) fn enter(app: App) -> App {
    let Some((levels, focus, now, pin)) = selection::on_level(&app) else {
        return app;
    };
    if let Some((side, row)) = selection::side_of(now) {
        let linked = selection::linked(levels, focus, side);
        let Some(other) = linked.get(row).map(|neighbor| neighbor.level) else {
            return app;
        };
        let screen = Screen::Level {
            focus: other,
            at: ColumnFocus::Middle,
            pin: Some(Pin { from: focus, side }),
        };
        return open(app, screen);
    }
    if let Place::File(file) = levels.get(focus).place {
        return open(app, contents(file));
    }
    // To the part with the most of what is being followed.
    let held = pin.and_then(|pin| {
        let parts = levels.holding(focus, pin.from, pin.side).into_iter();
        parts.min_by_key(|&(part, imports)| (Reverse(imports), part))
    });
    let part = held.map(|(part, _)| part);
    match part.or_else(|| levels.busiest(focus)) {
        Some(focus) => open(
            app,
            Screen::Level {
                focus,
                at: ColumnFocus::Middle,
                pin,
            },
        ),
        None => app,
    }
}

/// One step out: of the side of the focus, or of the open level. Around the whole project there
/// is only what was asked to stay in sight.
pub(super) fn leave(app: App) -> App {
    let Some((levels, focus, now, pin)) = selection::on_level(&app) else {
        return back(app);
    };
    let screen = |focus, pin| Screen::Level {
        focus,
        at: ColumnFocus::Middle,
        pin,
    };
    if now != ColumnFocus::Middle {
        let screen = screen(focus, pin);
        return App { screen, ..app };
    }
    match levels.get(focus).parent {
        Some(parent) if parent != LevelId::PROJECT => open(app, screen(parent, pin)),
        _ if pin.is_some() => unpinned(app),
        _ if app.lit.is_some() => App { lit: None, ..app },
        _ => notify(app, "this is the whole project"),
    }
}

/// Stops following a link.
pub(super) fn unpinned(app: App) -> App {
    match app.screen {
        Screen::Level { focus, at, .. } => {
            let pin = None;
            let screen = Screen::Level { focus, at, pin };
            App { screen, ..app }
        }
        _ => app,
    }
}

/// What a click on the screen of a level asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Click {
    /// To this step of the path.
    Step(LevelId),
    /// Stop following the link.
    Unpin,
    /// Put the focus here.
    Choose(LevelId, ColumnFocus),
    /// Open what is already in focus.
    Enter,
    /// A page down (`true`) or up.
    Page(bool),
}

/// The column of a side, and its row under the pointer.
fn side_at(axis: &axis::Axis, pointer: Position) -> Option<(Side, usize)> {
    let sides = [(Side::Users, 0), (Side::Used, 2)].into_iter();
    let mut found = sides.filter_map(|(side, index)| {
        let column = &axis.columns[index];
        let under = column.at(pointer)?;
        let mut linked = column
            .rows
            .iter()
            .filter(|row| matches!(row, Row::Linked(_)));
        Some((side, linked.position(|row| *row == under)?))
    });
    found.next()
}

pub(super) fn click(app: &App, pointer: Position) -> Option<Click> {
    let axis = axis::axis(app)?;
    let (_, focus, now, _) = selection::on_level(app)?;
    let mut steps = axis.steps.iter();
    if let Some((level, ..)) = steps.find(|(.., area)| area.contains(pointer)) {
        return Some(Click::Step(*level));
    }
    if axis
        .pin
        .as_ref()
        .is_some_and(|(_, area)| area.contains(pointer))
    {
        return Some(Click::Unpin);
    }
    let chosen = |focus_there, at_there| {
        if (focus, now) == (focus_there, at_there) {
            Click::Enter
        } else {
            Click::Choose(focus_there, at_there)
        }
    };
    if let Some(graph) = graph::graph(app) {
        let top = graph.extent().top(app.scroll);
        let card = graph.at(pointer, top)?;
        return Some(chosen(card, ColumnFocus::Middle));
    }
    if let Some((side, row)) = side_at(&axis, pointer) {
        return Some(chosen(focus, at(side, row)));
    }
    let middle = &axis.columns[1];
    let [above, below] = middle.hidden();
    let is_beside = (middle.area.x..middle.area.right()).contains(&pointer.x);
    if is_beside && above > 0 && pointer.y == axis.headings {
        return Some(Click::Page(false));
    }
    if is_beside && below > 0 && pointer.y == middle.area.bottom() {
        return Some(Click::Page(true));
    }
    match middle.at(pointer)? {
        Row::Part(part) => Some(chosen(part, ColumnFocus::Middle)),
        _ => None,
    }
}

/// The wheel over one of the sides walks through it. `None` out of them.
pub(super) fn wheel(app: &App, pointer: Position, is_down: bool) -> Option<App> {
    // The graph has no sides: the wheel looks around it.
    if selection::is_graph(app) {
        return None;
    }
    let axis = axis::axis(app)?;
    let (levels, focus, now, pin) = selection::on_level(app)?;
    let (side, _) = side_at(&axis, pointer)?;
    let count = selection::linked(levels, focus, side).len();
    let row = match selection::side_of(now) {
        Some((own, row)) if own == side => {
            let direction = if is_down {
                Direction::Down
            } else {
                Direction::Up
            };
            walk(row, count, direction)
        }
        _ => 0,
    };
    let at = at(side, row);
    let screen = Screen::Level { focus, at, pin };
    Some(App {
        screen,
        ..app.clone()
    })
}
