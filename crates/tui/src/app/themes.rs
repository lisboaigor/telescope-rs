//! Choosing a theme: the screen takes the colors of the row in focus, and `Esc` gives them back.

use std::path::Path;

use crate::action::{Action, Direction};
use ratatui::layout::Position;

use crate::popup::{self, Spot};
use crate::state::dialogs::{ThemePicker, ThemeRow, Tone};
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

/// Opens the list with the themes just read, on the group of the current one.
#[must_use]
pub fn receive(app: App, entries: Vec<Entry>) -> App {
    let is_current = |entry: &Entry| entry.name == app.theme_name && entry.theme.is_ok();
    let has_current = entries.iter().any(is_current);
    let picker = ThemePicker::new(entries, &app.theme_name, app.theme);
    // Its file may have changed since it was read. Without it, nothing changes until the focus
    // moves.
    let app = if has_current {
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
            picker.search(typing, &app.theme_name);
            app = preview(app, &picker);
            0
        }
        Action::Back if picker.typing.is_some() => {
            picker.search(None, &app.theme_name);
            0
        }
        Action::Back | Action::Undo | Action::Move(Direction::Left) if picker.group.is_some() => {
            picker.close();
            app = preview(app, &picker);
            0
        }
        Action::Enter | Action::Move(Direction::Right)
            if matches!(
                picker.rows.get(picker.selected),
                Some(ThemeRow::Group { .. })
            ) =>
        {
            picker.open(&app.theme_name);
            app = preview(app, &picker);
            0
        }
        Action::Enter => {
            let entry = picker.entry(picker.selected, &app.theme_name);
            let Some(name) = entry
                .filter(|entry| entry.theme.is_ok())
                .map(|entry| entry.name.clone())
            else {
                app.picker = Some(picker);
                return (app, Vec::new());
            };
            app = preview(app, &picker);
            app.theme_name.clone_from(&name);
            app.notice = Some(format!("theme: {name}"));
            return (app, vec![Effect::SaveTheme(name)]);
        }
        Action::Back | Action::ShowThemes => {
            app.theme = picker.before;
            return (app, Vec::new());
        }
        Action::CycleFolder(_) => {
            let other = match picker.tone {
                Tone::Dark => Tone::Light,
                Tone::Light => Tone::Dark,
            };
            picker.show(other, &app.theme_name);
            app = preview(app, &picker);
            0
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

/// A click tries the row, on the one in focus keeps or opens it, and out of the list cancels.
pub(super) fn click(mut app: App, pointer: Position) -> (App, Vec<Effect>) {
    let Some(mut picker) = app.picker.take() else {
        return (app, Vec::new());
    };
    let area = popup::themes(app.size, &picker);
    let is_inside = area.contains(pointer);
    let mut tabs = popup::theme_tabs(area).into_iter();
    if let Some((tone, _)) = tabs.find(|(_, place)| place.contains(pointer)) {
        picker.show(tone, &app.theme_name);
        app = preview(app, &picker);
        app.picker = Some(picker);
        return (app, Vec::new());
    }
    let spot = popup::theme_rows(app.size, &picker).at(pointer);
    let action = match spot {
        _ if !is_inside => Some(Action::ShowThemes),
        Some(Spot::Row(row)) if row == picker.selected => Some(Action::Enter),
        Some(Spot::Row(row)) if picker.is_usable(row) => {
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
    let entry = picker.entry(picker.selected, &app.theme_name);
    match entry.map(|entry| &entry.theme) {
        Some(Ok(theme)) => App {
            theme: *theme,
            ..app
        },
        _ => app,
    }
}
