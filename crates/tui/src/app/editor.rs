//! `o` and `e`: to the editor, and from it.

use std::path::{Path, PathBuf};

use telescope_rs_core::model::{Location, SymbolRef};
use telescope_rs_core::query::{self, Hit};
use telescope_rs_editor::Editor;

use crate::state::{App, Effect, Screen};
use crate::{graph, selection};

/// Without one, there is nothing to talk to.
const NONE: &str =
    "no editor: open Neovim on this project, or run inside of the terminal of VS Code";

/// Opens what is on the screen: the line of the cursor in the code dialog, the symbol in focus
/// or the file.
pub(super) fn open(app: App) -> (App, Vec<Effect>) {
    if app.editor.is_none() {
        return (super::notify(app, NONE), Vec::new());
    }
    match point(&app) {
        Some(location) => (app, vec![Effect::OpenInEditor(location)]),
        None => (super::notify(app, "there is no file in focus"), Vec::new()),
    }
}

fn point(app: &App) -> Option<Location> {
    let Some(reader) = &app.reader else {
        let (path, line) = selection::place_of_code(app)?;
        let line = line.unwrap_or(1);
        return Some(Location {
            path,
            line,
            column: 1,
        });
    };
    let source = app.source.as_ref().filter(|(path, _)| *path == reader.path);
    // An old version has other lines: only the number is good.
    let text = source
        .filter(|_| reader.past.is_none())
        .and_then(|(_, source)| source.as_ref().ok()?.lines.get(reader.line));
    // The column of the dialog counts characters, and a location counts bytes.
    let bytes = text.map_or(0, |line| {
        let before = line.chars().take(reader.column);
        before.map(char::len_utf8).sum()
    });
    Some(Location {
        path: reader.path.clone(),
        line: u32::try_from(reader.line + 1).ok()?,
        column: u32::try_from(bytes + 1).ok()?,
    })
}

/// Asks where the cursor of the editor is.
pub(super) fn ask(app: App) -> (App, Vec<Effect>) {
    let notice = match app.editor {
        None => NONE,
        Some(Editor::VsCode) => "VS Code does not tell where its cursor is",
        Some(Editor::Neovim { .. }) => return (app, vec![Effect::AskCursor]),
    };
    (super::notify(app, notice), Vec::new())
}

/// What became of [`Effect::OpenInEditor`].
#[must_use]
pub fn opened(app: App, result: Result<PathBuf, String>) -> App {
    let notice = match result {
        Ok(path) => {
            let root = app.project.as_ref().map(|project| project.root.as_path());
            let inner = root.and_then(|root| path.strip_prefix(root).ok());
            format!("opened {}", inner.unwrap_or(&path).display())
        }
        Err(error) => error,
    };
    super::notify(app, notice)
}

/// Goes to where the cursor of the editor is: the answer of [`Effect::AskCursor`].
#[must_use]
pub fn follow(app: App, place: Result<Option<Location>, String>) -> (App, Vec<Effect>) {
    let location = match place {
        Ok(Some(location)) => location,
        Ok(None) => return (super::notify(app, "the editor is on no file"), Vec::new()),
        Err(error) => return (super::notify(app, error), Vec::new()),
    };
    let Some(project) = app.project.clone() else {
        return (app, Vec::new());
    };
    let Some(file) = query::file_at(&project, &location.path) else {
        let notice = not_here(&location.path);
        return (super::notify(app, notice), Vec::new());
    };
    let before = app.screen.clone();
    // Whatever covered the screen was about another place.
    let app = App {
        search: None,
        reader: None,
        panel: None,
        commit: None,
        help: None,
        picker: None,
        command: None,
        scroll: 0,
        structure_scroll: 0,
        ..app
    };
    let mut app = match before {
        // Looking inside of a file goes on looking inside: at the symbol of that line.
        Screen::Contents { .. } | Screen::RelationColumns { .. } => {
            let symbol = SymbolRef { file, index: 0 };
            let mut app = super::open(app, Screen::Contents { symbol });
            app.jump = Some((file, location.line));
            super::land(app)
        }
        _ => super::go_to(app, &project, Hit::File(file)),
    };
    if app.screen != before {
        app = super::arrive(app, &before);
    }
    app.group = graph::group_in_focus(&app);
    let name = project.files[file.0 as usize].path.display();
    let notice = format!("the cursor is at {name}:{}", location.line);
    let app = super::notify(app, notice);
    let effects = super::missing(&app);
    (app, effects)
}

fn not_here(path: &Path) -> String {
    format!("{} is not in this project", path.display())
}
