//! What a click does. On a graph it chooses, and a click on what is already chosen opens it; a
//! name on a list or on a window leads to its place at once. Where each thing is comes from the
//! same functions that draw it.

use ratatui::layout::Position;
use telescope_rs_core::model::{Project, SymbolRef};
use telescope_rs_core::query::{self, Hit, Part};

use super::{
    cycle, git, imports, level, missing, navigate, notify, open, reader, relation_columns, show,
    themes, update,
};
use crate::action::{Action, Direction, Window};
use crate::popup::{self, Spot};
use crate::selection::{self, Goal};
use crate::state::dialogs::Page;
use crate::state::{App, ColumnFocus, Effect, Screen};
use crate::windows::{self, content};
use crate::{bars, cards, columns, files, keymap, keys, layout, scroll};

type Done = (App, Vec<Effect>);

/// The left button on whatever is on top there.
pub(super) fn click(mut app: App, pointer: Position) -> Done {
    app.windows.grabbed = None;
    if !layout::fits(app.size) {
        return (app, Vec::new());
    }
    if let Some(key) = bars::key_at(&app, pointer) {
        return play(app, key);
    }
    if let Some(page) = app.help {
        return on_help(app, page, pointer);
    }
    app.command = None;
    if app.picker.is_some() {
        return themes::click(app, pointer);
    }
    if app.commit.is_some() {
        let Some(project) = app.project.clone() else {
            return (app, Vec::new());
        };
        let before = app.screen.clone();
        let app = git::patch::update(app, &project, Action::Click(pointer));
        return arrived(app, &before);
    }
    if app.panel.is_some() {
        return on_panel(app, pointer);
    }
    if app.reader.is_some() {
        return reader::update(app, Action::Click(pointer));
    }
    let Some(project) = app.project.clone() else {
        return (app, Vec::new());
    };
    if app.search.is_some() {
        return on_search(app, &project, pointer);
    }
    if let Some(goal) = bars::step_at(&app, pointer) {
        return follow(app, goal);
    }
    on_tiles(app, &project, pointer)
}

/// After going somewhere: what the new screen needs is asked for.
fn arrived(mut app: App, before: &Screen) -> Done {
    if app.screen == *before {
        return (app, Vec::new());
    }
    app.scroll = 0;
    let effects = missing(&app);
    (app, effects)
}

/// Does what the keys with this name would do.
fn play(mut app: App, name: &str) -> Done {
    let mut effects = Vec::new();
    for key in keymap::keys_of(name).unwrap_or_default() {
        if let Some(action) = keymap::action_for(&app, key) {
            let (next, more) = update(app, action);
            app = next;
            effects.extend(more);
        }
    }
    (app, effects)
}

fn on_help(mut app: App, page: Page, pointer: Position) -> Done {
    let area = popup::help(app.size);
    if !area.contains(pointer) {
        app.help = None;
        return (app, Vec::new());
    }
    let mut tabs = popup::help_tabs(area).into_iter();
    if let Some((page, _)) = tabs.find(|(_, place)| place.contains(pointer)) {
        app.help = Some(page);
        return (app, Vec::new());
    }
    let rows = popup::help_rows(app.size, page);
    let row = rows.iter().find(|row| row.area.contains(pointer));
    let key = row.and_then(|row| match row.keys[..] {
        // What it does stands for the key.
        [(key, _)] => Some((row.section.place, key)),
        _ => {
            let mut keys = row.keys.iter();
            let (key, _) = keys.find(|(_, place)| place.contains(pointer))?;
            Some((row.section.place, *key))
        }
    });
    match key.filter(|(_, key)| keymap::keys_of(key).is_some()) {
        Some((place, key)) if place == keys::place(&app) => {
            app.help = None;
            play(app, key)
        }
        Some(_) => (notify(app, "this key does nothing here"), Vec::new()),
        None => (app, Vec::new()),
    }
}

fn on_panel(mut app: App, pointer: Position) -> Done {
    let Some(mut panel) = app.panel.take() else {
        return (app, Vec::new());
    };
    let area = popup::panel(app.size, &panel);
    if !area.contains(pointer) {
        return (app, Vec::new());
    }
    if panel.tab.is_some() {
        let mut tabs = popup::git_tabs(area).into_iter();
        if let Some((tab, _)) = tabs.find(|(_, place)| place.contains(pointer)) {
            return (git::open_tab(app, tab), Vec::new());
        }
    }
    let asked = popup::review_spot(app.size, &panel, pointer);
    if let Some(asked) = asked {
        app.panel = Some(panel);
        return update(app, Action::Review(asked));
    }
    let beside = popup::preview(app.size, &panel);
    if beside.is_some_and(|area| area.contains(pointer)) {
        super::peek::enter(&app, &mut panel);
        app.panel = Some(panel);
        return (app, Vec::new());
    }
    let spot = popup::answers(app.size, &panel).at(pointer);
    // A click on the list brings the keys back to it.
    if spot.is_some()
        && let Some(frame) = &mut panel.review
    {
        frame.peek = None;
    }
    let mut enters = false;
    match spot {
        Some(Spot::Row(row)) if panel.rows[row].target.is_some() => {
            panel.typing = None;
            panel.selected = row;
            enters = true;
        }
        Some(Spot::Hidden(row)) => {
            let is_down = row > panel.selected;
            panel.selected = row;
            // Not on a heading.
            for direction in [is_down, !is_down] {
                if panel.target().is_none() {
                    panel.walk(if direction {
                        Direction::Down
                    } else {
                        Direction::Up
                    });
                }
            }
        }
        _ => {}
    }
    app.panel = Some(panel);
    if enters {
        update(app, Action::Enter)
    } else {
        (app, Vec::new())
    }
}

fn on_search(mut app: App, project: &Project, pointer: Position) -> Done {
    if !popup::search(app.size).contains(pointer) {
        app.search = None;
        return (app, Vec::new());
    }
    if let Some(search) = &mut app.search {
        let found = query::search(project, &search.text, usize::MAX).len();
        if let Some(Spot::Row(row)) = popup::results(app.size, found).at(pointer) {
            search.selected = row;
            return update(app, Action::Enter);
        }
    }
    (app, Vec::new())
}

/// The graph, the windows and the lines between them.
fn on_tiles(mut app: App, project: &Project, pointer: Position) -> Done {
    let places = windows::places(&app);
    if let Some(placed) = places.iter().find(|at| at.number().contains(pointer)) {
        let action = Action::ToggleWindow(placed.window);
        return (windows::update(app, action), Vec::new());
    }
    let mut hints = places
        .iter()
        .flat_map(|placed| windows::hints(&app, placed));
    if let Some((_, action, _)) = hints.find(|(.., place)| place.contains(pointer)) {
        app.windows.chosen = None;
        return update(app, action);
    }
    if let Some(line) = windows::line_at(&app, pointer) {
        app.windows.grabbed = Some(line);
        return (app, Vec::new());
    }
    // While choosing a window, another one is only chosen.
    if let Some(chosen) = app.windows.chosen {
        let tile = windows::tile_at(&app, pointer);
        app.windows.chosen = tile.filter(|tile| *tile != chosen);
        if app.windows.chosen.is_some() {
            return (app, Vec::new());
        }
    }
    let under = places.iter().find(|placed| placed.area.contains(pointer));
    match under.map(|placed| (placed.window, placed)) {
        None => on_stage(app, project, pointer),
        Some((Window::Structure, _)) => on_structure(app, pointer),
        Some((Window::Folder, placed)) => {
            let before = app.screen.clone();
            let entry = content::entry_at(&app, project, placed.text(), pointer);
            let app = match entry {
                Some(Hit::File(file)) => cycle(app, |_| Some(file)),
                Some(hit) => level::go_to(app, hit),
                None => app,
            };
            arrived(app, &before)
        }
        Some((_, placed)) => {
            let text = placed.text();
            let link = text.contains(pointer).then(|| {
                let (x, y) = (pointer.x - text.x, usize::from(pointer.y - text.y));
                let mut links = placed.links.iter();
                links.find(|link| link.row == y && link.columns.contains(&x))
            });
            match link.flatten() {
                Some(link) => follow(app, link.goal),
                None => (app, Vec::new()),
            }
        }
    }
}

fn on_structure(app: App, pointer: Position) -> Done {
    if let Some(part) = windows::structure_part(&app, pointer) {
        let hit = match part {
            Part::Folder(folder) => Hit::Folder(folder),
            Part::File(file) => Hit::File(file),
        };
        return follow(app, Goal::Place(hit));
    }
    match windows::structure_line(&app, pointer) {
        Some(line) => {
            let app = reader::open(app, Some(line));
            let effects = reader::missing(&app).into_iter().collect();
            (app, effects)
        }
        None => (app, Vec::new()),
    }
}

fn follow(app: App, goal: Goal) -> Done {
    let before = app.screen.clone();
    let app = match goal {
        Goal::Open(level) => {
            let from = selection::level(&app);
            level::show(app, level, from)
        }
        Goal::Level(level) => open(app, level::on(level)),
        Goal::Place(hit) => level::go_to(app, hit),
        Goal::Imports(_) => show(app, imports),
        Goal::Relation(side) => match before {
            Screen::Contents { symbol } | Screen::RelationColumns { symbol, .. } => {
                match navigate::target(&app, symbol, side) {
                    Some(target) => navigate::follow(app, &target),
                    None if matches!(before, Screen::Contents { .. }) => {
                        open(app, relation_columns(symbol))
                    }
                    None => app,
                }
            }
            _ => app,
        },
    };
    arrived(app, &before)
}

/// Cells of the notice that there is more to see.
const MORE: u16 = 8;

fn on_stage(app: App, project: &Project, pointer: Position) -> Done {
    let mut tabs = bars::tabs(&app).into_iter();
    if let Some(tab) = tabs.find(|tab| tab.area.contains(pointer)) {
        return update(app, tab.action);
    }
    if let Some((column, spot)) = columns::at(&app, pointer) {
        return on_columns(app, project, column, spot);
    }
    if matches!(app.screen, Screen::Level { .. }) {
        return on_level(app, pointer);
    }
    let (Some(extent), Some(point)) = (scroll::extent(&app), scroll::in_drawing(&app, pointer))
    else {
        return (app, Vec::new());
    };
    let (body, top) = (scroll::body(&app), extent.top(app.scroll));
    if pointer.x + MORE >= body.right() {
        if pointer.y == body.y && top > 0 {
            return update(app, Action::Page(false));
        }
        if pointer.y + 1 == body.bottom() && top + extent.visible < extent.height {
            return update(app, Action::Page(true));
        }
    }
    let (Screen::Contents { symbol }, Some(index)) = (&app.screen, cards::symbol_at(&app, point))
    else {
        return (app, Vec::new());
    };
    if index == symbol.index {
        return update(app, Action::Enter);
    }
    let file = symbol.file;
    let symbol = SymbolRef { file, index };
    let app = App {
        screen: Screen::Contents { symbol },
        jump: None,
        ..app
    };
    let app = still(app, top);
    let effects = missing(&app);
    (app, effects)
}

/// Nothing moves under the pointer, so that a second click is on the same place.
fn still(mut app: App, top: u16) -> App {
    if let Some(extent) = scroll::extent(&app) {
        app.scroll = i32::from(top) - i32::from(extent.start);
    }
    app
}

fn on_level(app: App, pointer: Position) -> Done {
    let Some(click) = level::click(&app, pointer) else {
        return (app, Vec::new());
    };
    match click {
        level::Click::Step(step) => follow(app, Goal::Open(step)),
        level::Click::Unpin => (level::unpinned(app), Vec::new()),
        level::Click::Page(is_down) => update(app, Action::Page(is_down)),
        level::Click::Enter => update(app, Action::Enter),
        level::Click::Choose(focus, at) => {
            let top = scroll::extent(&app).map_or(0, |extent| extent.top(app.scroll));
            let pin = selection::on_level(&app).and_then(|(.., pin)| pin);
            let screen = Screen::Level { focus, at, pin };
            (still(App { screen, ..app }, top), Vec::new())
        }
    }
}

/// A side leads to its place, and the middle chooses.
fn on_columns(mut app: App, project: &Project, column: usize, spot: Spot) -> Done {
    let (Spot::Row(row) | Spot::Hidden(row)) = spot;
    let side = match column {
        0 => ColumnFocus::Left(row),
        1 => ColumnFocus::Middle,
        _ => ColumnFocus::Right(row),
    };
    let before = app.screen.clone();
    match &mut app.screen {
        Screen::FileColumns { file, focus } => {
            *focus = side;
            if side == ColumnFocus::Middle {
                let folder = project.files[file.0 as usize].folder;
                *file = project.folders[folder.0 as usize].files[row];
            }
        }
        Screen::RelationColumns { symbol, focus } => {
            *focus = side;
            if side == ColumnFocus::Middle
                && let Some(outline) = app.outlines.get(&symbol.file)
            {
                symbol.index = files::symbol_order(&query::symbol_groups(outline))[row];
            }
        }
        _ => {}
    }
    let is_chosen = side != ColumnFocus::Middle || app.screen == before;
    if is_chosen && matches!(spot, Spot::Row(_)) {
        return update(app, Action::Enter);
    }
    let effects = if app.screen == before {
        Vec::new()
    } else {
        missing(&app)
    };
    (app, effects)
}

/// The wheel is about the column under the pointer: the focus goes there first. `None` if it is
/// there already.
pub(super) fn to_column(app: &App, pointer: Position) -> Option<App> {
    let (column, _) = columns::at(app, pointer)?;
    let mut app = app.clone();
    let (Screen::FileColumns { focus, .. } | Screen::RelationColumns { focus, .. }) =
        &mut app.screen
    else {
        return None;
    };
    let own = match focus {
        ColumnFocus::Left(_) => 0,
        ColumnFocus::Middle => 1,
        ColumnFocus::Right(_) => 2,
    };
    *focus = match column {
        0 => ColumnFocus::Left(0),
        1 => ColumnFocus::Middle,
        _ => ColumnFocus::Right(0),
    };
    (own != column).then_some(app)
}
