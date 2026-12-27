//! Choosing a theme: the screen takes the colors of the row in focus, and `Esc` gives them back.

use std::path::Path;

use crate::action::{Action, Direction};
use ratatui::layout::Position;

use crate::popup::{self, Spot};
use crate::state::dialogs::ThemePicker;
use crate::state::{App, Effect};
use crate::theme::file::{self, Entry, ThemeError};

/// Starts with the theme called `name`.
///
/// # Errors
///
/// See [`ThemeError`].
pub fn start(app: App, folder: Option<&Path>, name: &str) -> Result<App, ThemeError> {
    let theme = file::load(folder, name)?;
    Ok(App {
        theme,
        theme_name: name.to_owned(),
        ..app
    })
}

/// Opens the list with the themes just read, on the current one.
#[must_use]
pub fn receive(app: App, entries: Vec<Entry>) -> App {
    let is_current = |entry: &Entry| entry.name == app.theme_name && entry.theme.is_ok();
    let selected = entries.iter().position(is_current);
    let picker = ThemePicker {
        selected: selected.unwrap_or(0),
        all: entries.clone(),
        entries,
        typing: None,
        before: app.theme,
    };
    // Its file may have changed since it was read. Without it, nothing changes until the focus
    // moves.
    let app = if selected.is_some() {
        preview(app, &picker)
    } else {
        app
    };
    App {
        picker: Some(picker),
        ..app
    }
}

/// Applies an action while the list is open.
pub(super) fn update(mut app: App, action: Action) -> (App, Vec<Effect>) {
    let Some(mut picker) = app.picker.take() else {
        return (app, Vec::new());
    };
    let rows = match action {
        Action::StartSearch | Action::SearchInput(_) | Action::SearchErase => {
            let mut typed = picker.typing.clone().unwrap_or_default();
            let typing = match action {
                Action::SearchInput(letter) => {
                    typed.push(letter);
                    Some(typed)
                }
                // Nothing left to erase: the letters are keys again.
                Action::SearchErase => typed.pop().map(|_| typed),
                _ => Some(typed),
            };
            picker.search(typing);
            app = preview(app, &picker);
            0
        }
        Action::Back if picker.typing.is_some() => {
            picker.search(None);
            0
        }
        Action::Enter => {
            let entry = picker.entries.get(picker.selected);
            let Some(entry) = entry.filter(|entry| entry.theme.is_ok()) else {
                app.picker = Some(picker);
                return (app, Vec::new());
            };
            app = preview(app, &picker);
            app.theme_name.clone_from(&entry.name);
            app.notice = Some(format!("theme: {}", entry.name));
            let save = Effect::SaveTheme(entry.name.clone());
            return (app, vec![save]);
        }
        Action::Back | Action::ShowThemes => {
            app.theme = picker.before;
            return (app, Vec::new());
        }
        Action::Move(Direction::Up) | Action::Wheel(_, false) => -1,
        Action::Move(Direction::Down) | Action::Wheel(_, true) => 1,
        Action::Page(false) => -10,
        Action::Page(true) => 10,
        Action::Edge(false) => isize::MIN,
        Action::Edge(true) => isize::MAX,
        _ => 0,
    };
    if rows != 0 {
        picker.walk(rows);
        app = preview(app, &picker);
    }
    app.picker = Some(picker);
    (app, Vec::new())
}

/// A click on a theme tries it, on the one in focus keeps it, and out of the list cancels.
pub(super) fn click(mut app: App, pointer: Position) -> (App, Vec<Effect>) {
    let Some(mut picker) = app.picker.take() else {
        return (app, Vec::new());
    };
    let is_inside = popup::themes(app.size, &picker).contains(pointer);
    let spot = popup::theme_rows(app.size, &picker).at(pointer);
    let action = match spot {
        _ if !is_inside => {
            picker.typing = None;
            Some(Action::Back)
        }
        Some(Spot::Row(row)) if row == picker.selected => Some(Action::Enter),
        Some(Spot::Row(row)) if picker.entries[row].theme.is_ok() => {
            picker.selected = row;
            app = preview(app, &picker);
            None
        }
        _ => None,
    };
    app.picker = Some(picker);
    match action {
        Some(action) => update(app, action),
        None => (app, Vec::new()),
    }
}

/// The screen with the colors of the row in focus.
fn preview(app: App, picker: &ThemePicker) -> App {
    match picker
        .entries
        .get(picker.selected)
        .map(|entry| &entry.theme)
    {
        Some(Ok(theme)) => App {
            theme: *theme,
            ..app
        },
        _ => app,
    }
}
