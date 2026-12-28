//! The tiles on the screen: how much room the graph and each window get. They never overlap. What
//! each window says is in [`content`], and how the screen is divided, in [`crate::tiles`].

use ratatui::layout::{Margin, Position, Rect};
use ratatui::text::Line;
use telescope_rs_core::model::Project;
use telescope_rs_core::query::Part as Inside;

use crate::action::{Action, Direction, Window};
use crate::canvas::width;
use crate::layout;
use crate::selection;
use crate::state::windows::Windows;
use crate::state::{App, Screen};
use crate::tiles::{self, Axis, Node, Part, Tile};

pub mod content;
pub mod file;

/// A window in its place, with its content.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// Which one.
    pub window: Window,
    /// Where, with the border.
    pub area: Rect,
    /// On the border.
    pub title: String,
    /// Content, one line per row.
    pub lines: Vec<Line<'static>>,
    /// The names in the content that lead somewhere.
    pub links: Vec<content::Anchor>,
}

impl Placed {
    /// Room of the content.
    #[must_use]
    pub const fn text(&self) -> Rect {
        self.area.inner(Margin::new(2, 2))
    }

    /// Where the number is, on the border.
    #[must_use]
    pub const fn number(&self) -> Rect {
        Rect::new(self.area.right().saturating_sub(5), self.area.y, 3, 1)
    }
}

/// What can be asked for on the bottom border of a window, and where.
#[must_use]
pub fn hints(app: &App, placed: &Placed) -> Vec<(&'static str, Action, Rect)> {
    let hints: &[(&str, Action)] = match placed.window {
        Window::Structure if selection::folder(app).is_some() => &[],
        Window::Structure => &[("v reads the code", Action::OpenReader)],
        Window::Details => &[
            ("H history", Action::ShowHistory),
            ("A people", Action::ShowPeople),
        ],
        Window::Activity | Window::Folder => &[],
    };
    let y = placed.area.bottom().saturating_sub(1);
    let mut end = placed.area.right().saturating_sub(3);
    let places = hints.iter().rev().map(|&(text, action)| {
        let start = end.saturating_sub(width(text));
        end = start.saturating_sub(3);
        (text, action, Rect::new(start, y, width(text), 1))
    });
    let mut places: Vec<_> = places.collect();
    places.reverse();
    places
}

/// Rows of the border, with an empty one at the top and another at the bottom.
const FRAME_ROWS: u16 = 4;
/// Columns and rows below which a window says nothing.
const LEAST_WINDOW: (u16, u16) = (layout::LIST_WIDTH, 5);
/// The same for the graph: a window that would leave it with less does not open.
const LEAST_STAGE: (u16, u16) = (44, 16);
/// The windows give way to the graph until it has this, unless the user says otherwise.
const GOOD_STAGE: (u16, u16) = (60, 23);
/// Rows of a window above or below the graph.
const BESIDE_STAGE: u16 = 8;
/// Which window opens first, if there is no room for all of them.
const PRIORITY: [Window; 4] = [
    Window::Structure,
    Window::Details,
    Window::Folder,
    Window::Activity,
];

/// What is along the axis.
const fn along(axis: Axis, (width, height): (u16, u16)) -> u16 {
    match axis {
        Axis::Row => width,
        Axis::Column => height,
    }
}

/// Columns and rows that a node takes with each window in its smallest size, and the graph in
/// this one. There is an empty cell between two parts.
fn least(node: &Node, stage: (u16, u16)) -> (u16, u16) {
    match node {
        Node::Tile(Tile::Stage) => stage,
        Node::Tile(Tile::Window(_)) => LEAST_WINDOW,
        Node::Split(axis, parts) => {
            let sizes = parts.iter().map(|part| least(&part.node, stage));
            let gaps = parts.len().saturating_sub(1) as u16;
            let (widths, heights): (Vec<_>, Vec<_>) = sizes.unzip();
            let sum = |sizes: &[u16]| sizes.iter().sum::<u16>() + gaps;
            let largest = |sizes: &[u16]| sizes.iter().max().copied().unwrap_or(0);
            match axis {
                Axis::Row => (sum(&widths), largest(&heights)),
                Axis::Column => (largest(&widths), sum(&heights)),
            }
        }
    }
}

/// Width that the windows of a node ask for.
fn good_width(app: &App, node: &Node) -> u16 {
    match node {
        Node::Tile(Tile::Window(Window::Folder)) => layout::LIST_WIDTH,
        Node::Tile(_) => layout::side_width(app.size.width),
        Node::Split(axis, parts) => {
            let widths = parts.iter().map(|part| good_width(app, &part.node));
            match axis {
                Axis::Row => widths.sum::<u16>() + parts.len().saturating_sub(1) as u16,
                Axis::Column => widths.max().unwrap_or(0),
            }
        }
    }
}

/// Takes from the largest ones that can give, or gives to the one at `rest`, until all of them
/// take exactly `room`. None gets smaller than its least.
fn settle(sizes: &mut [u16], least: &[u16], room: u16, rest: usize) {
    for (size, &least) in sizes.iter_mut().zip(least) {
        *size = (*size).max(least);
    }
    let mut taken: u16 = sizes.iter().sum();
    while taken > room {
        let givers = (0..sizes.len()).filter(|&index| sizes[index] > least[index]);
        let Some(largest) = givers.max_by_key(|&index| sizes[index]) else {
            return;
        };
        sizes[largest] -= 1;
        taken -= 1;
    }
    sizes[rest] += room - taken;
}

/// Cells of each part along the axis. `needed` says how many rows the content of a window takes
/// in an area; it is not asked about what is beside the graph.
fn sizes(
    app: &App,
    (axis, parts): (Axis, &[Part]),
    area: Rect,
    needed: &dyn Fn(Window, Rect) -> u16,
) -> Vec<u16> {
    let count = parts.len() as u16;
    let room = along(axis, (area.width, area.height)).saturating_sub(count.saturating_sub(1));
    let smallest = |stage| -> Vec<u16> {
        let sizes = parts.iter().map(|part| least(&part.node, stage));
        sizes.map(|size| along(axis, size)).collect()
    };
    let least = smallest(LEAST_STAGE);
    let stage = parts.iter().position(|part| part.node.has(Tile::Stage));
    let mut sizes: Vec<u16> = match (stage, axis) {
        // What is around the graph says how much it wants, and the graph has the rest.
        (Some(stage), _) => {
            let mut sizes: Vec<u16> = parts
                .iter()
                .map(|part| match axis {
                    Axis::Row => good_width(app, &part.node),
                    Axis::Column => BESIDE_STAGE.max(area.height / 3),
                })
                .collect();
            sizes[stage] = 0;
            let mut good = least.clone();
            good[stage] = smallest(GOOD_STAGE)[stage];
            if good.iter().sum::<u16>() > room {
                good[stage] = least[stage];
                // Even the smallest windows leave the graph less than what is good.
                sizes.fill(0);
            }
            settle(&mut sizes, &good, room, stage);
            sizes
        }
        (None, Axis::Row) => vec![room / count; parts.len()],
        (None, Axis::Column) => column(app, parts, area, room, needed),
    };
    let rest = match stage {
        Some(stage) => stage,
        None if axis == Axis::Row => parts.len() - 1,
        None => (0..sizes.len())
            .max_by_key(|&index| sizes[index])
            .unwrap_or(0),
    };
    settle(&mut sizes, &least, room, rest);

    for index in 1..parts.len() {
        let slack = |index: usize| i16::try_from(sizes[index].saturating_sub(least[index]));
        let (before, after) = (slack(index - 1), slack(index));
        let shift = parts[index - 1].shift;
        let shift = shift.clamp(-before.unwrap_or(i16::MAX), after.unwrap_or(i16::MAX));
        sizes[index - 1] = sizes[index - 1].saturating_add_signed(shift);
        sizes[index] = sizes[index].saturating_add_signed(-shift);
    }
    sizes
}

/// Rows of windows one below the other. The ones that do not fill take what their content needs,
/// up to a limit; the others share the rest.
fn column(
    app: &App,
    parts: &[Part],
    area: Rect,
    room: u16,
    needed: &dyn Fn(Window, Rect) -> u16,
) -> Vec<u16> {
    let fitting = |part: &Part| match part.node {
        Node::Tile(Tile::Window(window)) if !window.fills() => Some(window),
        _ => None,
    };
    let count = parts.len() as u16;
    let filling = parts.iter().filter(|part| fitting(part).is_none()).count() as u16;
    // With something to share the room with, no content takes more than this.
    let limit = match filling {
        0 => room / count,
        // Among the symbols, the code matters more than the list of links.
        _ if file::shows_code(app) => room / 3,
        _ => room / 2,
    };
    let space = Rect {
        height: limit,
        ..area
    };
    let heights: Vec<Option<u16>> = parts
        .iter()
        .map(|part| Some(needed(fitting(part)?, space).min(limit)))
        .collect();
    let mut left = room.saturating_sub(heights.iter().flatten().sum());
    let mut sharing = filling;
    let heights = heights.into_iter().map(|height| {
        height.unwrap_or_else(|| {
            let share = left / sharing.max(1);
            left -= share;
            sharing = sharing.saturating_sub(1);
            share
        })
    });
    heights.collect()
}

/// Areas of the parts of a split, in order.
fn divided(axis: Axis, area: Rect, sizes: &[u16]) -> Vec<Rect> {
    let mut from = 0;
    let areas = sizes.iter().map(|&size| {
        let start = from;
        from += size + 1;
        match axis {
            Axis::Row => Rect::new(area.x + start, area.y, size, area.height),
            Axis::Column => Rect::new(area.x, area.y + start, area.width, size),
        }
    });
    areas.collect()
}

/// Whether the window should be open, if there is room.
fn is_wanted(app: &App, window: Window) -> bool {
    let has_content = match app.screen {
        Screen::Loading => false,
        Screen::FileColumns { .. } | Screen::Contents { .. } => true,
        _ => window != Window::Folder,
    };
    let toggled = app.windows.toggled.iter();
    let chosen = toggled
        .filter(|(other, _)| *other == window)
        .map(|&(_, is_shown)| is_shown)
        .next_back();
    let is_open = match window {
        // The columns of that screen already have the same names.
        Window::Folder => !matches!(app.screen, Screen::FileColumns { .. }),
        // The three columns of a level need the width.
        _ if matches!(app.screen, Screen::Level { .. }) => {
            app.size.width >= layout::SIDE_OF_LEVEL_FROM
        }
        _ => app.size.width >= layout::SIDE_FROM,
    };
    has_content && chosen.unwrap_or(is_open)
}

/// Tiles on the screen. If there is no room for all the windows, the last ones the user opened
/// come first.
fn shown(app: &App) -> Vec<Tile> {
    let desk = layout::desk(app.size);
    let toggled = app.windows.toggled.iter().rev().map(|(window, _)| *window);
    let mut tiles = vec![Tile::Stage];
    for window in toggled.chain(PRIORITY) {
        let tile = Tile::Window(window);
        if tiles.contains(&tile) || !is_wanted(app, window) {
            continue;
        }
        tiles.push(tile);
        let node = app.windows.tiles.only(&tiles);
        let (width, height) = node.map_or((0, 0), |node| least(&node, LEAST_STAGE));
        if width > desk.width || height > desk.height {
            tiles.pop();
        }
    }
    tiles
}

/// The division of the screen, without what is hidden.
fn root(app: &App) -> Node {
    let node = app.windows.tiles.only(&shown(app));
    node.unwrap_or(Node::Tile(Tile::Stage))
}

/// Whether the window is on the screen.
#[must_use]
pub fn is_shown(app: &App, window: Window) -> bool {
    shown(app).contains(&Tile::Window(window))
}

/// Room of the graph.
#[must_use]
pub fn stage(app: &App) -> Rect {
    let mut area = layout::desk(app.size);
    let mut node = root(app);
    while let Node::Split(axis, mut parts) = node {
        let Some(index) = parts.iter().position(|part| part.node.has(Tile::Stage)) else {
            break;
        };
        let sizes = sizes(app, (axis, &parts), area, &|_, _| 0);
        area = divided(axis, area, &sizes)[index];
        node = parts.swap_remove(index).node;
    }
    area
}

/// Every tile on the screen and its area.
#[must_use]
pub fn tiles(app: &App) -> Vec<(Tile, Rect)> {
    let needed = |window: Window, area: Rect| {
        let project = app.project.as_ref();
        let filled = project.and_then(|project| filled(app, project, window, area));
        filled.map_or(LEAST_WINDOW.1, |placed| {
            placed.lines.len() as u16 + FRAME_ROWS
        })
    };
    let mut tiles = Vec::new();
    let mut pending = vec![(root(app), layout::desk(app.size))];
    while let Some((node, area)) = pending.pop() {
        match node {
            Node::Tile(tile) => tiles.push((tile, area)),
            Node::Split(axis, parts) => {
                let sizes = sizes(app, (axis, &parts), area, &needed);
                let areas = divided(axis, area, &sizes);
                let nodes = parts.into_iter().map(|part| part.node);
                pending.extend(nodes.zip(areas).rev());
            }
        }
    }
    tiles
}

/// Windows on the screen.
#[must_use]
pub fn places(app: &App) -> Vec<Placed> {
    let (Some(project), true) = (&app.project, layout::fits(app.size)) else {
        return Vec::new();
    };
    let tiles = tiles(app).into_iter();
    let placed = tiles.filter_map(|(tile, area)| match tile {
        Tile::Stage => None,
        Tile::Window(window) => filled(app, project, window, area),
    });
    placed.collect()
}

/// The window with the content that fits in `area`. `None` if not even the border does.
fn filled(app: &App, project: &Project, window: Window, area: Rect) -> Option<Placed> {
    let space = content::Space {
        width: area.width.checked_sub(4)?,
        rows: area.height.checked_sub(FRAME_ROWS)?,
    };
    let (title, text) = match window {
        Window::Folder => {
            let (title, lines) = content::folder(app, project, space);
            (title, lines.into())
        }
        Window::Activity => ("Activity".into(), content::activity(app, space).into()),
        Window::Details => content::details(app, project, space),
        // Without a file there is nothing to say, but the room is still of the window.
        Window::Structure => {
            let found = file::lines(app, project, space);
            let (title, lines) = found.unwrap_or_else(|| ("Structure".into(), Vec::new()));
            (title, lines.into())
        }
    };
    Some(Placed {
        window,
        area,
        title,
        lines: text.lines,
        links: text.links,
    })
}

/// Whether the pointer is on the structure.
#[must_use]
pub fn is_over_structure(app: &App, pointer: Position) -> bool {
    let mut places = places(app).into_iter();
    places.any(|placed| placed.window == Window::Structure && placed.area.contains(pointer))
}

/// Row of the structure window under the pointer, counting what is scrolled away. `None` out
/// of the window and on its title.
fn structure_row(app: &App, pointer: Position) -> Option<usize> {
    if !is_over_structure(app, pointer) {
        return None;
    }
    let places = places(app);
    let area = places
        .iter()
        .find(|placed| placed.window == Window::Structure)?
        .area;
    let row = pointer.y.checked_sub(area.y + 1)?;
    // The first row inside is empty.
    let row = usize::from(row.saturating_sub(1));
    let rows = area.height.saturating_sub(FRAME_ROWS);
    Some(file::first_row(app, rows)? + row)
}

/// Line of the code, from 0, that what is under the pointer leads to.
#[must_use]
pub fn structure_line(app: &App, pointer: Position) -> Option<usize> {
    file::line_at(app, structure_row(app, pointer)?)
}

/// Subfolder or file under the pointer, when the window shows a folder.
#[must_use]
pub fn structure_part(app: &App, pointer: Position) -> Option<Inside> {
    file::part_at(app, structure_row(app, pointer)?)
}

/// Rows of the structure.
#[must_use]
pub fn structure_rows(app: &App) -> u16 {
    let places = places(app);
    let found = places
        .iter()
        .find(|placed| placed.window == Window::Structure);
    found.map_or(0, |placed| placed.area.height.saturating_sub(FRAME_ROWS))
}

/// Whether the action is always for the windows.
#[must_use]
pub const fn is_about(action: Action) -> bool {
    matches!(
        action,
        Action::ToggleWindow(_)
            | Action::ChooseWindow
            | Action::PushWindow(_)
            | Action::TurnWindow
            | Action::ResizeWindow(_)
            | Action::ResetWindows
    )
}

/// Applies an action to the windows. The ones that are not about them are ignored.
#[must_use]
pub fn update(mut app: App, action: Action) -> App {
    let before = shown(&app);
    let chosen = app.windows.chosen.filter(|tile| before.contains(tile));
    match (action, chosen) {
        (Action::ToggleWindow(window), _) => {
            let is_open = before.contains(&Tile::Window(window));
            app.windows.toggled.retain(|(other, _)| *other != window);
            app.windows.toggled.push((window, !is_open));
            let after = shown(&app);
            let gone = before.iter().find_map(|tile| match tile {
                Tile::Window(other) if *other != window && !after.contains(tile) => Some(*other),
                _ => None,
            });
            if let Some(gone) = gone {
                let number = gone.number();
                app.notice = Some(format!("no room for all: {number} gave its place"));
            }
            app.windows.chosen = chosen.filter(|tile| after.contains(tile));
        }
        (Action::ResetWindows, _) => app.windows = Windows::default(),
        (Action::ChooseWindow, _) => {
            // By number, wherever they are, and then the graph.
            let number = |tile: &Tile| match tile {
                Tile::Window(window) => window.number(),
                Tile::Stage => u8::MAX,
            };
            let mut order = before;
            order.sort_by_key(number);
            let current = chosen.as_ref().map_or(0, number);
            let next = order.iter().find(|tile| number(tile) > current);
            app.windows.chosen = next.or(order.first()).copied();
            if order.len() < 2 {
                app.windows.chosen = None;
                app.notice = Some("no window is open: 1, 2 and 4 show them".into());
            }
        }
        (Action::Move(direction), Some(tile)) => {
            app.windows.chosen = towards(&app, tile, direction).or(Some(tile));
        }
        (Action::PushWindow(direction), Some(tile)) => {
            let mut next = app.windows.tiles.clone();
            // A step over what is hidden would look like nothing happened.
            for _ in PRIORITY {
                next = tiles::push(&next, tile, direction, &before);
                if !is_alike(next.only(&before), app.windows.tiles.only(&before)) {
                    app = arranged(app, next);
                    break;
                }
            }
        }
        (Action::TurnWindow, Some(tile)) => {
            let next = tiles::turn(&app.windows.tiles, tile, &before);
            app = arranged(app, next);
        }
        (Action::ResizeWindow(direction), Some(tile)) => app = resize(app, tile, direction),
        (Action::Enter | Action::Back, _) => app.windows.chosen = None,
        _ => {}
    }
    app
}

/// Whether both divide the screen in the same way, whatever the sizes.
fn is_alike(one: Option<Node>, other: Option<Node>) -> bool {
    match (one, other) {
        (Some(Node::Split(one, parts)), Some(Node::Split(other, others))) => {
            one == other
                && parts.len() == others.len()
                && parts
                    .into_iter()
                    .zip(others)
                    .all(|(one, other)| is_alike(Some(one.node), Some(other.node)))
        }
        (one, other) => one == other,
    }
}

/// Divides the screen in another way, if everything that is open still fits.
fn arranged(app: App, tiles: Node) -> App {
    let count = shown(&app).len();
    let next = App {
        windows: Windows {
            tiles,
            ..app.windows.clone()
        },
        ..app.clone()
    };
    if shown(&next).len() == count {
        next
    } else {
        App {
            notice: Some("there is no room for it there".into()),
            ..app
        }
    }
}

/// The line between two tiles that is under the pointer: the one after this tile, in this axis.
/// The borders beside it count too.
#[must_use]
pub fn line_at(app: &App, pointer: Position) -> Option<(Tile, Axis)> {
    let tiles = tiles(app);
    let mut lines = tiles.iter().flat_map(|&(tile, area)| {
        let rows = (area.y..area.bottom()).contains(&pointer.y);
        let columns = (area.x..area.right()).contains(&pointer.x);
        let row = rows && pointer.x.abs_diff(area.right()) <= 1;
        let column = columns && pointer.y.abs_diff(area.bottom()) <= 1;
        [
            row.then_some((tile, Axis::Row)),
            column.then_some((tile, Axis::Column)),
        ]
    });
    let shown = shown(app);
    lines.find_map(|line| {
        let (tile, axis) = line?;
        tiles::slide(&app.windows.tiles, tile, axis, 0, &shown).map(|_| (tile, axis))
    })
}

/// Takes the line the mouse is moving to the pointer, or as close to it as it can get.
#[must_use]
pub fn drag(mut app: App, pointer: Position) -> App {
    let Some((tile, axis)) = app.windows.grabbed else {
        return app;
    };
    let line = |app: &App| {
        let tiles = tiles(app);
        let own = tiles.iter().find(|(other, _)| *other == tile);
        own.map(|(_, area)| i32::from(along(axis, (area.right(), area.bottom()))))
    };
    let to = i32::from(along(axis, (pointer.x, pointer.y)));
    let (Some(from), shown) = (line(&app), shown(&app)) else {
        return app;
    };
    let Some(cells) = i16::try_from(to - from).ok().filter(|&cells| cells != 0) else {
        return app;
    };
    let old = app.windows.tiles.clone();
    // More than once only if the line was farther than the screen allows now.
    for _ in 0..40 {
        let Some(next) = tiles::slide(&app.windows.tiles, tile, axis, cells, &shown) else {
            break;
        };
        app.windows.tiles = next;
        match line(&app) {
            Some(now) if now == to => return app,
            Some(now) if now != from => {
                // It stopped at a limit. What is past it would have to be undone first.
                let excess = i16::try_from(now - to).unwrap_or(0);
                let next = tiles::slide(&app.windows.tiles, tile, axis, excess, &shown);
                app.windows.tiles = next.unwrap_or(app.windows.tiles);
                return app;
            }
            _ => {}
        }
    }
    app.windows.tiles = old;
    app
}

/// Tile under the pointer.
#[must_use]
pub fn tile_at(app: &App, pointer: Position) -> Option<Tile> {
    let mut tiles = tiles(app).into_iter();
    tiles.find_map(|(tile, area)| area.contains(pointer).then_some(tile))
}

/// The closest tile in a direction, among those in front of this one.
fn towards(app: &App, tile: Tile, direction: Direction) -> Option<Tile> {
    let tiles = tiles(app);
    let (_, own) = tiles.iter().find(|(other, _)| *other == tile)?;
    let shared = |from: u16, to: u16, other_from: u16, other_to: u16| {
        to.min(other_to).saturating_sub(from.max(other_from))
    };
    let ahead = tiles.iter().filter_map(|(other, area)| {
        let distance = match direction {
            Direction::Left => own.x.checked_sub(area.right()),
            Direction::Right => area.x.checked_sub(own.right()),
            Direction::Up => own.y.checked_sub(area.bottom()),
            Direction::Down => area.y.checked_sub(own.bottom()),
        }?;
        let touching = match Axis::of(direction).0 {
            Axis::Row => shared(own.y, own.bottom(), area.y, area.bottom()),
            Axis::Column => shared(own.x, own.right(), area.x, area.right()),
        };
        (touching > 0).then_some((distance, std::cmp::Reverse(touching), *other))
    });
    let closest = ahead.min_by_key(|&(distance, touching, _)| (distance, touching));
    closest.map(|(.., tile)| tile)
}

/// Makes a tile wider (right), narrower (left), taller (down) or shorter (up). At a limit nothing
/// changes, so that each step back undoes one step.
fn resize(mut app: App, tile: Tile, direction: Direction) -> App {
    let (axis, is_larger) = Axis::of(direction);
    let step: i16 = match axis {
        Axis::Row => 4,
        Axis::Column => 1,
    };
    let size = |app: &App| {
        let tiles = tiles(app);
        let own = tiles.iter().find(|(other, _)| *other == tile);
        own.map_or(0, |(_, area)| along(axis, (area.width, area.height)))
    };
    let (shown, before) = (shown(&app), size(&app));
    let old = app.windows.tiles.clone();
    let cells = if is_larger { step } else { -step };
    // More than once only if the line was farther than the screen allows now.
    for _ in 0..40 {
        let Some(next) = tiles::grow(&app.windows.tiles, tile, axis, cells, &shown) else {
            break;
        };
        app.windows.tiles = next;
        if size(&app).abs_diff(before) >= step.unsigned_abs() {
            return app;
        }
    }
    app.windows.tiles = old;
    let limit = match direction {
        Direction::Left => "narrower",
        Direction::Right => "wider",
        Direction::Up => "shorter",
        Direction::Down => "taller",
    };
    app.notice = Some(format!("it cannot get {limit}"));
    app
}
