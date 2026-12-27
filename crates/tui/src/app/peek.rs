//! Walking through the changes of a file beside the list of the review.

use std::path::{Path, PathBuf};

use telescope_rs_core::git::{Patch, PatchKind, PatchLine};
use telescope_rs_core::model::Project;
use telescope_rs_core::review::parts::{self, Part};

use super::git::patch;
use super::{notify, questions};
use crate::action::{Action, Direction, InReview};
use crate::ask::Request;
use crate::panel::{Panel, Peek, Target};
use crate::popup;
use crate::state::App;

/// Rows of a step of a page: about what is seen below the reasons.
const PAGE: i32 = 15;

/// The file of the row in focus, if it is one with changes.
fn focused(panel: &Panel) -> Option<&PathBuf> {
    match panel.target()? {
        Target::Patch(_, path) => Some(path),
        _ => None,
    }
}

/// The rows of the changes of one file, from its name.
fn of_file<'a>(lines: &'a [PatchLine], path: &Path) -> &'a [PatchLine] {
    let is_name = |line: &PatchLine| line.kind == PatchKind::File;
    let start = lines
        .iter()
        .position(|line| is_name(line) && Path::new(&line.text) == path);
    let Some(start) = start else {
        return &[];
    };
    let rest = &lines[start + 1..];
    let end = rest.iter().position(is_name).unwrap_or(rest.len());
    &lines[start..=start + end]
}

/// The changes of one file, as they arrived.
fn file_patch(app: &App, path: &Path) -> Option<Patch> {
    let full = app.preview.as_ref()?;
    Some(Patch {
        lines: of_file(&full.lines, path).to_vec(),
        ..Patch::clone(full)
    })
}

/// What is shown of a file, without its name: what changed, with what was read folded, or the
/// whole of it. `None` while git has not answered.
#[must_use]
pub fn lines(app: &App, path: &Path, whole: bool) -> Option<Vec<PatchLine>> {
    let lines = if whole {
        let (of, patch) = app.whole.as_ref()?;
        (of == path).then(|| patch.lines.clone())?
    } else {
        patch::fold(&file_patch(app, path)?, &patch::seen(app))
            .0
            .lines
    };
    Some(lines.into_iter().skip(1).collect())
}

/// Puts the keys on the changes of the file in focus. `false` where there is no room for them,
/// or nothing to walk through yet.
pub(super) fn enter(app: &App, panel: &mut Panel) -> bool {
    if popup::preview(app.size, panel).is_none() {
        return false;
    }
    let Some(path) = focused(panel) else {
        return false;
    };
    let Some(lines) = lines(app, path, false).filter(|lines| !lines.is_empty()) else {
        return false;
    };
    let entry = panel.rows.get(panel.selected);
    let about = entry.and_then(|row| row.about.as_ref()?.line);
    let is_change = |line: &PatchLine| matches!(line.kind, PatchKind::Added | PatchKind::Removed);
    // The line it is about, or the first one that changed.
    let at = about
        .and_then(|number| lines.iter().position(|line| line.number == Some(number)))
        .or_else(|| lines.iter().position(is_change));
    let Some(frame) = &mut panel.review else {
        return false;
    };
    frame.peek = Some(Peek {
        line: at.unwrap_or(0),
        whole: false,
    });
    true
}

/// Where each change starts.
fn changes(lines: &[PatchLine]) -> impl DoubleEndedIterator<Item = usize> + '_ {
    let is_change = |line: &PatchLine| matches!(line.kind, PatchKind::Added | PatchKind::Removed);
    (0..lines.len()).filter(move |&at| {
        let is_first = at == 0 || !is_change(&lines[at - 1]);
        let is_folded = lines[at].kind == PatchKind::Note && lines[at].text.starts_with('✓');
        (is_change(&lines[at]) && is_first) || is_folded
    })
}

fn put(app: &mut App, peek: Option<Peek>) {
    if let Some(frame) = app.panel.as_mut().and_then(|panel| panel.review.as_mut()) {
        frame.peek = peek;
    }
}

/// Changes between what changed and the whole file, staying at the same line.
fn switch(mut app: App, project: &Project, path: &Path, at: Peek) -> App {
    let whole = !at.whole;
    let number = lines(&app, path, at.whole).and_then(|lines| {
        let after = lines.iter().skip(at.line);
        after.filter_map(|line| line.number).next()
    });
    let is_here = app.whole.as_ref().is_some_and(|(of, _)| of == path);
    if whole && !is_here {
        let since = project.diff.as_ref().map(|diff| diff.review.since.clone());
        if let Some(since) = since {
            app.asking.push(Request::Whole(since, path.to_path_buf()));
        }
    }
    let shown = lines(&app, path, whole);
    let line = shown.and_then(|lines| {
        let same = |line: &PatchLine| line.number >= number && line.number.is_some();
        lines.iter().position(same)
    });
    // Until git answers, the line is kept by its number.
    let line = line.unwrap_or_else(|| number.map_or(0, |number| number as usize - 1));
    put(&mut app, Some(Peek { line, whole }));
    app
}

/// The stretch of change at the row in focus, or the next one.
fn stretch(app: &App, path: &Path, at: Peek) -> Option<Part> {
    let file = file_patch(app, path)?;
    if !at.whole {
        let (_, stretches) = patch::fold(&file, &patch::seen(app));
        // The rows shown do not have the name of the file.
        let found = stretches
            .into_iter()
            .find(|(rows, _)| rows.end > at.line + 1);
        return found.map(|(_, part)| part);
    }
    let shown = lines(app, path, true)?;
    let number = shown.iter().skip(at.line).find_map(|line| line.number)?;
    parts::parts(&file.lines).into_iter().find(|part| {
        let rows = &file.lines[part.rows.clone()];
        rows.iter().any(|line| line.number >= Some(number))
    })
}

/// Marks that stretch as read, or takes the mark away, and goes to the next change.
fn mark(mut app: App, project: &Project, path: &Path, at: Peek) -> App {
    let Some(part) = stretch(&app, path, at) else {
        return notify(app, "no stretch to mark from here on");
    };
    let mut seen = patch::seen(&app);
    let is_now_read = patch::toggle(&mut seen, project, &part);
    patch::save(&mut app, project, seen);
    let mut app = questions::redraw_review(app, project);
    if let Some(lines) = lines(&app, path, at.whole) {
        let next = changes(&lines).find(|&line| line > at.line);
        let line = next.filter(|_| is_now_read).unwrap_or(at.line);
        let line = line.min(lines.len().saturating_sub(1));
        put(&mut app, Some(Peek { line, ..at }));
    }
    app
}

/// Applies an action while the keys are on the changes. The flag says whether it was about them.
pub(super) fn update(mut app: App, project: &Project, action: Action) -> (App, bool) {
    let Some(at) = app.peek() else {
        return (app, false);
    };
    let Some(path) = app.panel.as_ref().and_then(focused).cloned() else {
        return (app, false);
    };
    let lines = lines(&app, &path, at.whole).unwrap_or_default();
    let last = lines.len().saturating_sub(1);
    let by = |rows: i32| {
        let line = i64::try_from(at.line).unwrap_or(0) + i64::from(rows);
        usize::try_from(line).unwrap_or(0).min(last)
    };
    let line = match action {
        Action::Move(Direction::Up) => by(-1),
        Action::Move(Direction::Down) => by(1),
        Action::Scroll(is_down) => by(if is_down { 3 } else { -3 }),
        Action::Page(is_down) => by(if is_down { PAGE } else { -PAGE }),
        Action::Edge(is_end) => by(if is_end { i32::MAX } else { i32::MIN }),
        Action::NextSymbol(true) => changes(&lines).find(|&it| it > at.line).unwrap_or(at.line),
        Action::NextSymbol(false) => {
            let before = changes(&lines).rev().find(|&it| it < at.line);
            before.unwrap_or(at.line)
        }
        Action::ToggleSeen => return (mark(app, project, &path, at), true),
        Action::Enter | Action::Review(InReview::Whole) => {
            return (switch(app, project, &path, at), true);
        }
        Action::Back | Action::Move(Direction::Left) => {
            put(&mut app, None);
            return (app, true);
        }
        // The list moves under the keys: they go back to it.
        Action::Review(InReview::Order) => {
            put(&mut app, None);
            return (app, false);
        }
        Action::Move(Direction::Right) => at.line,
        _ => return (app, false),
    };
    put(&mut app, Some(Peek { line, ..at }));
    (app, true)
}
