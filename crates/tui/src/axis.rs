//! Where everything goes on the screen of a level: who uses the focus on the left, what is beside
//! it in the middle and what it uses on the right. Moving, clicking and drawing need the same
//! places.

use ratatui::layout::{Margin, Position, Rect};
use telescope_rs_core::query::{LevelId, Levels, Neighbor, Side};

use crate::action::Window;
use crate::canvas::{fit, width};
use crate::layout::{Extent, centered};
use crate::selection::{linked, on_level, side_of};
use crate::state::{App, Pin};
use crate::{names, windows};

/// A row of a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// Something directly inside of the open level.
    Part(LevelId),
    /// Something linked to the focus.
    Linked(Neighbor),
    /// Where this layer starts, from 0.
    Layer(usize),
    /// From here on, what has no link to the others.
    Apart,
    /// From here on, what is out of the open level.
    Outside,
}

/// A list with what is in sight of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// Room of the rows.
    pub area: Rect,
    /// All of them.
    pub rows: Vec<Row>,
    /// The first one in sight.
    pub top: usize,
}

impl Column {
    /// The rows in sight, and where each one goes.
    pub fn visible(&self) -> impl Iterator<Item = (u16, Row)> {
        let rows = self.rows.iter().skip(self.top).copied();
        (self.area.y..self.area.bottom()).zip(rows)
    }

    /// How many rows there are above and below what is in sight.
    #[must_use]
    pub fn hidden(&self) -> [usize; 2] {
        let end = self.top + usize::from(self.area.height);
        [self.top, self.rows.len().saturating_sub(end)]
    }

    /// The row under the pointer.
    #[must_use]
    pub fn at(&self, pointer: Position) -> Option<Row> {
        let mut rows = self.visible().filter(|_| self.area.contains(pointer));
        rows.find(|&(y, _)| y == pointer.y).map(|(_, row)| row)
    }
}

/// Everything on the screen of a level, in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Axis {
    /// The open level.
    pub open: LevelId,
    /// What is in focus inside of it.
    pub focus: LevelId,
    /// The levels down to the open one, with their names.
    pub steps: Vec<(LevelId, String, Rect)>,
    /// The link that is being followed.
    pub pin: Option<(String, Rect)>,
    /// Row of the headings.
    pub headings: u16,
    /// Who uses the focus, what is in the open level and what the focus uses.
    pub columns: [Column; 3],
    /// Row where the lines meet the column in the middle.
    pub middle: u16,
    /// Room to say more about what is in focus, if no window does.
    pub strip: Option<Rect>,
}

/// Rows above the lists: the path, the kind of each step, the pin and the headings.
const HEAD: u16 = 4;
/// Rows of the strip, with the line above it.
const STRIP: u16 = 4;
/// Below this height of the inside of the stage, the lists need the room of the strip.
const STRIP_FROM: u16 = 22;
/// Cells between two steps of the path.
const BETWEEN: u16 = 3;
/// Widest name of a step.
const STEP: u16 = 28;
/// Widest columns: on a wide screen, longer ones would only take the names apart.
const WIDEST: [u16; 2] = [56, 64];

fn parts(levels: &Levels, open: LevelId) -> Vec<Row> {
    let order = levels.order(open);
    let mut rows = Vec::new();
    for (index, layer) in order.layers.iter().enumerate() {
        rows.push(Row::Layer(index));
        rows.extend(layer.iter().copied().map(Row::Part));
    }
    if !order.apart.is_empty() && !order.layers.is_empty() {
        rows.push(Row::Apart);
    }
    rows.extend(order.apart.iter().copied().map(Row::Part));
    // The heading is already above the first layer, unless the project names it.
    if rows.first() == Some(&Row::Layer(0)) && !levels.are_layers_named(open) {
        rows.remove(0);
    }
    rows
}

fn side_rows(levels: &Levels, focus: LevelId, side: Side) -> Vec<Row> {
    let open = levels.get(focus).parent;
    let linked = linked(levels, focus, side);
    let is_out = |neighbor: &Neighbor| levels.get(neighbor.level).parent != open;
    let inside = linked
        .iter()
        .take_while(|neighbor| !is_out(neighbor))
        .count();
    let has_outside = inside < linked.len();
    let mut rows: Vec<Row> = linked.into_iter().map(Row::Linked).collect();
    if has_outside {
        rows.insert(inside, Row::Outside);
    }
    rows
}

/// Room of the lists, and of the strip if there is one.
fn rooms(app: &App) -> (Rect, Option<Rect>) {
    let inside = windows::stage(app).inner(Margin::new(1, 1));
    let has_strip = inside.height >= STRIP_FROM && !windows::is_shown(app, Window::Details);
    let strip = if has_strip { STRIP } else { 0 };
    // The row below the lists says how many are missing.
    let height = inside.height.saturating_sub(HEAD + strip + 1);
    let lists = Rect {
        y: inside.y + HEAD,
        height,
        ..inside
    };
    let strip = has_strip.then(|| Rect {
        y: inside.bottom() - STRIP,
        height: STRIP,
        ..inside
    });
    (lists, strip)
}

fn extent_of(rows: &[Row], focus: LevelId, visible: u16) -> Extent {
    let row = rows.iter().position(|row| *row == Row::Part(focus));
    let (row, count) = (row.unwrap_or(0) as u16, rows.len() as u16);
    Extent {
        height: count,
        visible,
        start: centered(row, count, visible),
    }
}

/// How much of the column in the middle is in sight.
#[must_use]
pub fn extent(app: &App) -> Option<Extent> {
    let (levels, focus, ..) = on_level(app)?;
    let rows = parts(levels, levels.get(focus).parent?);
    Some(extent_of(&rows, focus, rooms(app).0.height))
}

/// Cells between two columns.
const fn gap(room: u16) -> u16 {
    if room >= 80 { 6 } else { 4 }
}

/// Places the three columns side by side, in the middle of the room.
fn divided(room: Rect) -> [Rect; 3] {
    let gap = gap(room.width);
    let free = room.width.saturating_sub(2 * gap);
    let side = (free * 31 / 100).min(WIDEST[0]);
    let middle = free.saturating_sub(2 * side).min(WIDEST[1]);
    let taken = 2 * (side + gap) + middle;
    let x = room.x + room.width.saturating_sub(taken) / 2;
    let column = |x, width| Rect { x, width, ..room };
    [
        column(x, side),
        column(x + side + gap, middle),
        column(x + side + 2 * gap + middle, side),
    ]
}

/// Column of the line that joins the rows of a side. `areas` are those of the three columns.
#[must_use]
pub const fn trunk(areas: [Rect; 3], side: Side) -> u16 {
    let [left, middle, right] = areas;
    let half = (middle.x - left.x - left.width) / 2;
    match side {
        Side::Users => left.x + left.width + half - 1,
        Side::Used => right.x - half - 1,
    }
}

/// Everything in its place. `None` on the other screens.
#[must_use]
pub fn axis(app: &App) -> Option<Axis> {
    let (levels, focus, at, pin) = on_level(app)?;
    let open = levels.get(focus).parent?;
    let inside = windows::stage(app).inner(Margin::new(1, 1));
    let (lists, strip) = rooms(app);
    let areas = divided(lists);

    let rows = parts(levels, open);
    let top = extent_of(&rows, focus, lists.height).top(app.scroll);
    let own = rows.iter().position(|row| *row == Row::Part(focus));
    let last = lists.bottom().saturating_sub(1).max(lists.y);
    // Out of sight, the lines go towards it.
    let middle = (lists.y + own.unwrap_or(0) as u16)
        .saturating_sub(top)
        .clamp(lists.y, last);
    let parts = Column {
        area: areas[1],
        rows,
        top: usize::from(top),
    };

    let side = |side: Side, area: Rect| {
        let rows = side_rows(levels, focus, side);
        let selected = side_of(at).filter(|(other, _)| *other == side);
        let selected = selected.map_or(0, |(_, row)| {
            let linked = rows.iter().enumerate();
            let mut linked = linked.filter(|(_, row)| matches!(row, Row::Linked(_)));
            linked.nth(row).map_or(0, |(index, _)| index)
        });
        let count = rows.len() as u16;
        let height = count.min(area.height);
        // Around the focus, as far as the room goes.
        let y = middle
            .saturating_sub(height / 2)
            .clamp(area.y, area.bottom() - height);
        Column {
            area: Rect { y, height, ..area },
            top: usize::from(centered(selected as u16, count, height)),
            rows,
        }
    };
    let columns = [
        side(Side::Users, areas[0]),
        parts,
        side(Side::Used, areas[2]),
    ];

    let pin = pin.map(|Pin { from, side }| {
        let name = fit(&names::level(levels, from), 40);
        let text = match side {
            Side::Users => format!("▲ who uses {name} ✕"),
            Side::Used => format!("▼ what {name} uses ✕"),
        };
        let text = fit(&text, inside.width);
        let taken = width(&text);
        let area = Rect::new(inside.right() - taken, inside.y + 2, taken, 1);
        (text, area)
    });
    Some(Axis {
        open,
        focus,
        steps: steps(levels, open, inside),
        pin,
        headings: inside.y + HEAD - 1,
        columns,
        middle,
        strip,
    })
}

/// The path to the open level. Without room for all of it, the end matters more.
fn steps(levels: &Levels, open: LevelId, inside: Rect) -> Vec<(LevelId, String, Rect)> {
    let steps = levels.path(open).into_iter().map(|id| {
        let name = fit(&names::level(levels, id), STEP);
        let kind = names::place(levels.get(id).place);
        let taken = width(&name).max(width(kind));
        (id, name, taken)
    });
    let mut steps: Vec<_> = steps.collect();
    let room = inside.width.saturating_sub(2);
    let total = |steps: &[(LevelId, String, u16)]| -> u16 {
        steps.iter().map(|(.., taken)| taken + BETWEEN).sum()
    };
    while steps.len() > 1 && total(&steps) > room + BETWEEN {
        steps.remove(0);
    }
    let mut x = inside.x + 1;
    let placed = steps.into_iter().map(|(id, name, taken)| {
        let area = Rect::new(x, inside.y, taken, 1);
        x += taken + BETWEEN;
        (id, name, area)
    });
    placed.collect()
}
