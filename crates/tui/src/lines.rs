//! What git says about the lines on the screen: of the code dialog, or of the symbol in focus.

use telescope_rs_core::git::{Blame, Hunk};
use telescope_rs_core::model::{Commit, FileId};

use crate::ask::Version;
use crate::state::{App, Screen};
use crate::{files, selection};

/// First and last line, from 1, of the symbol in focus on the screens of symbols.
#[must_use]
pub fn lines_in_focus(app: &App) -> Option<(u32, u32)> {
    if !matches!(
        app.screen,
        Screen::Contents { .. } | Screen::RelationColumns { .. }
    ) {
        return None;
    }
    let (path, line) = selection::place_of_code(app)?;
    let line = line?;
    match &app.source {
        Some((read, Ok(source))) if *read == path => {
            let last = files::last_line(source, line.saturating_sub(1) as usize);
            Some((line, u32::try_from(last + 1).unwrap_or(line)))
        }
        _ => None,
    }
}

/// File whose lines are on the screen: of the code dialog, or of the symbol in focus. `None`
/// outside the project.
#[must_use]
pub fn version(app: &App) -> Option<Version> {
    let project = app.project.as_ref()?;
    let on_disk = |file: FileId| Version {
        path: project.files[file.0 as usize].path.clone(),
        hash: None,
    };
    match (&app.reader, &app.screen) {
        (Some(reader), _) => match &reader.past {
            Some(past) => Some(past.version.clone()),
            None => reader.file.map(on_disk),
        },
        (None, Screen::Contents { symbol } | Screen::RelationColumns { symbol, .. }) => {
            Some(on_disk(symbol.file))
        }
        _ => None,
    }
}

/// Authors of the lines on the screen, if they have arrived.
#[must_use]
pub fn blame(app: &App) -> Option<&Blame> {
    let version = version(app)?;
    match &app.blame {
        Some((read, Ok(blame))) if *read == version => Some(blame),
        _ => None,
    }
}

/// Where the file on the screen is not as in the last commit. Of an old one, nowhere.
#[must_use]
pub fn hunks(app: &App) -> &[Hunk] {
    match (version(app), &app.hunks) {
        (Some(Version { path, hash: None }), Some((read, hunks))) if *read == path => hunks,
        _ => &[],
    }
}

/// Commit of the focused line of the code dialog. `None` before git answers and on a line
/// that is not committed.
#[must_use]
pub fn commit_of_line(app: &App) -> Option<&Commit> {
    let blame = blame(app)?;
    let index = (*blame.lines.get(app.reader.as_ref()?.line)?)?;
    blame.commits.get(index)
}
