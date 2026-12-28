//! The first and the last row of the screen: the path to what is in focus, and the keys that
//! matter now. Drawing them and clicking on them need the same places.

use telescope_rs_editor::Editor;

use ratatui::layout::{Position, Rect};
use telescope_rs_core::query::{Hit, LevelId, Place};

use crate::action::Action;
use crate::canvas::{fit_path, width};
use crate::selection::{self, Goal};
use crate::state::{App, Screen};
use crate::{keys, layout, names, windows};

/// Name of the program.
pub const NAME: &str = "◆ telescope-rs";
/// The editor that was found, on the right of the first row.
#[must_use]
pub const fn editor(app: &App) -> &'static str {
    match app.editor {
        None => "○ no editor",
        Some(Editor::Neovim { .. }) => "● neovim",
        Some(Editor::VsCode) => "● vs code",
    }
}
const BETWEEN: &str = " › ";

/// The path on the first row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trail {
    /// First column.
    pub x: u16,
    /// What fits: the end of it matters more.
    pub text: String,
    /// How many modules and files there are.
    pub counts: String,
    /// Each step and where it leads.
    steps: Vec<(String, Goal)>,
}

/// The path to what is in focus. `None` without a project.
#[must_use]
pub fn trail(app: &App) -> Option<Trail> {
    let project = app.project.as_ref()?;
    let area = layout::title(app.size);
    let levels = app.levels.as_ref()?;
    let mut steps = vec![(project.name.clone(), Goal::Open(LevelId::PROJECT))];
    // The screen of a level has its own path.
    let file = selection::current_file(app);
    let file = file.filter(|_| !matches!(app.screen, Screen::Level { .. }));
    if let Some(file) = file {
        let path = levels.path(levels.of(Hit::File(file))).into_iter().skip(1);
        steps.extend(path.map(|id| {
            let goal = match levels.get(id).place {
                Place::File(_) => Goal::Level(id),
                _ => Goal::Open(id),
            };
            let name = names::level(levels, id);
            (name.trim_end_matches('/').to_owned(), goal)
        }));
    }
    let mut counts = format!(
        "{} · {}",
        names::count(project.modules.len(), "module"),
        names::count(project.files.len(), "file")
    );
    if app.is_draft {
        // The lines of the map come with the imports.
        if app.wants_review && app.files_read >= project.files.len() {
            counts.push_str(" · looking at what changed…");
        } else {
            let read = names::count(app.files_read, "file");
            counts.push_str(&format!(" · reading the imports… {read}"));
        }
    }
    let x = area.x + width(NAME) + 3;
    let right = area.right().saturating_sub(width(editor(app)) + 1);
    let room = right.saturating_sub(x + width(&counts) + 6);
    let texts: Vec<&str> = steps.iter().map(|(text, _)| text.as_str()).collect();
    Some(Trail {
        x,
        text: fit_path(&texts.join(BETWEEN), room),
        counts,
        steps,
    })
}

/// Where the step of the path under the pointer leads.
#[must_use]
pub fn step_at(app: &App, pointer: Position) -> Option<Goal> {
    let trail = trail(app)?;
    let area = Rect::new(trail.x, layout::title(app.size).y, width(&trail.text), 1);
    if !area.contains(pointer) {
        return None;
    }
    // What does not fit was cut at the beginning, so the places are counted from the end.
    let mut end = area.right();
    for (text, goal) in trail.steps.iter().rev() {
        let start = end.saturating_sub(width(text));
        if (start..end).contains(&pointer.x) {
            return Some(*goal);
        }
        end = start.saturating_sub(width(BETWEEN));
    }
    None
}

/// Some keys on the last row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hint {
    /// Room of the keys and of what they do.
    pub area: Rect,
    /// The keys.
    pub keys: &'static [&'static str],
    /// What they do.
    pub text: &'static str,
}

/// First column of the keys, after the mode.
pub const HINTS_FROM: u16 = 11;

/// Room of some keys and of what they do.
fn hint_width((keys, text): (&[&str], &str)) -> u16 {
    let spaces = keys.len().saturating_sub(1) as u16;
    keys.iter().map(|key| width(key)).sum::<u16>() + spaces + width(text) + 3
}

/// The keys on the last row: those that matter now, unless a notice takes their place, and the one
/// that shows all of them.
#[must_use]
pub fn hints(app: &App) -> Vec<Hint> {
    const HELP: (&[&str], &str) = (&["?"], "all keys");
    let area = layout::footer(app.size);
    let hint = |x, (keys, text)| Hint {
        area: Rect::new(x, area.y, hint_width((keys, text)), 1),
        keys,
        text,
    };
    let mut hints = Vec::new();
    let mut end = area.right().saturating_sub(1);
    if app.help.is_none() {
        end = end.saturating_sub(hint_width(HELP) + 2);
        hints.push(hint(end, HELP));
    }
    let mut x = area.x + HINTS_FROM;
    let all = keys::bar(app)
        .iter()
        .filter(|_| app.notice.is_none() && app.command.is_none());
    for &keys in all {
        let hint = hint(x, keys);
        x = hint.area.right() + 2;
        // Keys without their explanation are of no use: whole or not at all.
        if x > end {
            break;
        }
        hints.push(hint);
    }
    hints
}

/// The key under the pointer on the last row. What they do stands for the key if there is only
/// one.
#[must_use]
pub fn key_at(app: &App, pointer: Position) -> Option<&'static str> {
    let hints = hints(app);
    let hint = hints.iter().find(|hint| hint.area.contains(pointer))?;
    if let [key] = hint.keys {
        return Some(key);
    }
    let mut x = hint.area.x + 1;
    hint.keys.iter().copied().find(|key| {
        let cells = x..x + width(key);
        x = cells.end + 1;
        cells.contains(&pointer.x)
    })
}

/// A view of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tab {
    /// Its key.
    pub key: char,
    /// Its name.
    pub name: &'static str,
    /// What shows it.
    pub action: Action,
    /// Where.
    pub area: Rect,
    /// It is the one on the screen.
    pub is_current: bool,
}

/// The three views of a file, above them. None on the other screens.
#[must_use]
pub fn tabs(app: &App) -> Vec<Tab> {
    let current = match app.screen {
        Screen::FileColumns { .. } => 'g',
        Screen::Contents { .. } => 's',
        _ => return Vec::new(),
    };
    let area = windows::stage(app);
    let mut x = area.x + 2;
    let tabs = [
        ('t', "map", Action::ShowPlace),
        ('g', "imports", Action::ShowImports),
        ('s', "contents", Action::ShowContents),
    ];
    let tabs = tabs.into_iter().map(|(key, name, action)| {
        let area = Rect::new(x, area.y + 1, width(name) + 4, 1);
        x = area.right() + 1;
        Tab {
            key,
            name,
            action,
            area,
            is_current: key == current,
        }
    });
    tabs.collect()
}
