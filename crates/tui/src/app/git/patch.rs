//! The dialog with changes: of a commit, of what is not committed or of a branch.

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ratatui::layout::{Margin, Position, Rect, Size};
use telescope_rs_core::git::{Patch, PatchKind, PatchLine};
use telescope_rs_core::model::Project;
use telescope_rs_core::query::{self, Hit};
use telescope_rs_core::review::parts::{self, Part};

use super::open_link;
use crate::action::{Action, Direction};
use crate::app::{go_to, notify, questions};
use crate::ask::{Reply, Request, Shown};
use crate::layout;
use crate::names;
use crate::reader::{self, FOOTER_ROWS, HEADER_ROWS};
use crate::reviewed::Seen;
use crate::state::dialogs::CommitView;
use crate::state::{App, Effect};

/// A row of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row<'a> {
    /// Of the message, below its first line. Empty between it and the changes.
    Message(&'a str),
    /// Of the changes.
    Change(&'a PatchLine),
}

/// The message and then the changes.
#[must_use]
pub fn rows(patch: &Patch) -> Vec<Row<'_>> {
    let mut rows: Vec<_> = patch.body.lines().map(Row::Message).collect();
    if !rows.is_empty() {
        rows.push(Row::Message(""));
    }
    rows.extend(patch.lines.iter().map(Row::Change));
    rows
}

/// Opens the dialog, on the changes of `about` once they arrive.
pub(crate) fn open(mut app: App, shown: Shown, about: PathBuf) -> App {
    app.asking.push(Request::Patch(shown.clone()));
    app.commit = Some(CommitView {
        shown,
        about,
        patch: None,
        line: 0,
        full: None,
    });
    app
}

/// Rows of changes that the dialog shows at once.
const MOST: usize = 20_000;

/// The stretches of a patch, each with where it is once what was read is folded.
type Stretches = Vec<(Range<usize>, Part)>;

/// The patch with each stretch that was read folded into one row.
#[must_use]
pub fn fold(full: &Patch, seen: &Seen) -> (Patch, Stretches) {
    let mut lines = Vec::new();
    let mut stretches = Vec::new();
    let mut done = 0;
    for part in parts::parts(&full.lines) {
        lines.extend_from_slice(&full.lines[done..part.rows.start]);
        done = part.rows.end;
        let start = lines.len();
        let is_read = seen
            .get(&part.path)
            .is_some_and(|read| read.contains(&part.stamp));
        if is_read {
            let count = names::count(part.rows.len() - 1, "line");
            lines.push(PatchLine {
                kind: PatchKind::Note,
                text: format!("✓ read · {count} · space shows them again"),
                number: None,
            });
        } else {
            lines.extend_from_slice(&full.lines[part.rows.clone()]);
        }
        stretches.push((start..lines.len(), part));
    }
    lines.extend_from_slice(&full.lines[done..]);
    let folded = Patch {
        lines,
        ..full.clone()
    };
    (folded, stretches)
}

/// Of a patch too long to show, only the file asked about.
fn cut(mut patch: Patch, about: &Path) -> Patch {
    if patch.lines.len() <= MOST {
        return patch;
    }
    let mut is_about = false;
    patch.lines.retain(|line| {
        if line.kind == PatchKind::File {
            is_about = Path::new(&line.text).starts_with(about);
        }
        is_about
    });
    patch.is_cut = true;
    patch.lines.truncate(MOST);
    patch
}

pub(super) fn receive(mut app: App, shown: &Shown, reply: Result<Reply, String>) -> App {
    let seen = seen(&app);
    // Kept to show beside the list of the review.
    if let (Shown::Review(_), Ok(Reply::Patch(patch))) = (shown, &reply) {
        app.preview = Some(Arc::new(patch.clone()));
    }
    if let Some(view) = app.commit.as_mut().filter(|view| view.shown == *shown) {
        view.patch = match reply {
            Ok(Reply::Patch(patch)) if matches!(shown, Shown::Review(_)) => {
                let patch = cut(patch, &view.about);
                let (folded, _) = fold(&patch, &seen);
                view.full = Some(Arc::new(patch));
                view.line = first_about(&folded, &view.about);
                Some(Ok(Arc::new(folded)))
            }
            Ok(Reply::Patch(patch)) => {
                view.line = first_about(&patch, &view.about);
                Some(Ok(Arc::new(patch)))
            }
            Ok(_) => None,
            Err(message) => Some(Err(message)),
        };
    }
    app
}

/// Moves the focus `by` rows.
pub(crate) fn scroll(mut app: App, by: i32) -> App {
    if let Some(view) = &mut app.commit {
        let count = match &view.patch {
            Some(Ok(patch)) => rows(patch).len(),
            _ => 0,
        };
        let line = i64::try_from(view.line).unwrap_or(i64::MAX) + i64::from(by);
        view.line = usize::try_from(line)
            .unwrap_or(0)
            .min(count.saturating_sub(1));
    }
    app
}

/// Marks a stretch as read, or takes the mark away. Whether it is read now.
pub(crate) fn toggle(seen: &mut Seen, project: &Project, part: &Part) -> bool {
    let read = seen.entry(part.path.clone()).or_default();
    let is_now_read = read.insert(part.stamp);
    if !is_now_read {
        read.remove(&part.stamp);
        // The mark of the whole file would keep it read.
        let parts = project.diff.iter().flat_map(|diff| &diff.review.parts);
        let parts: BTreeSet<u64> = parts
            .filter(|(path, _)| **path == part.path)
            .flat_map(|(_, stamps)| stamps.iter().copied())
            .collect();
        read.retain(|stamp| parts.contains(stamp));
    }
    if seen.get(&part.path).is_some_and(BTreeSet::is_empty) {
        seen.remove(&part.path);
    }
    is_now_read
}

/// Keeps what was read, here and for the next time.
pub(crate) fn save(app: &mut App, project: &Project, seen: Seen) {
    app.reviewed.insert(project.root.clone(), seen.clone());
    app.pending.push(Effect::SaveReviewed {
        root: project.root.clone(),
        seen,
    });
}

/// What was read in this project.
pub(crate) fn seen(app: &App) -> Seen {
    let root = app.project.as_ref().map(|project| &project.root);
    let seen = root.and_then(|root| app.reviewed.get(root));
    seen.cloned().unwrap_or_default()
}

/// Marks the stretch in focus as read, or takes the mark away, and goes to the next one to
/// read.
fn mark(mut app: App, project: &Project) -> App {
    let mut seen = seen(&app);
    let Some(view) = &mut app.commit else {
        return app;
    };
    let Some(full) = view.full.clone() else {
        return app;
    };
    let (_, stretches) = fold(&full, &seen);
    // On the name of a file, or between stretches, it is about the next one.
    let Some((rows, part)) = stretches.iter().find(|(rows, _)| rows.end > view.line) else {
        return notify(app, "no stretch to mark from here on");
    };
    view.line = view.line.max(rows.start);
    let is_now_read = toggle(&mut seen, project, part);
    let (folded, stretches) = fold(&full, &seen);
    if is_now_read {
        let next = stretches.iter().find(|(rows, part)| {
            rows.start > view.line
                && !seen
                    .get(&part.path)
                    .is_some_and(|read| read.contains(&part.stamp))
        });
        view.line = next.map_or(view.line, |(rows, _)| rows.start);
    }
    view.line = view.line.min(folded.lines.len().saturating_sub(1));
    view.patch = Some(Ok(Arc::new(folded)));
    save(&mut app, project, seen);
    // The list below says what was read.
    questions::redraw_review(app, project)
}

/// Applies an action to the dialog.
pub(crate) fn update(mut app: App, project: &Project, action: Action) -> App {
    let page = i32::from(reader::rows(app.size).saturating_sub(2)).max(1);
    match action {
        Action::Back => app.commit = None,
        Action::ToggleSeen => return mark(app, project),
        Action::Move(Direction::Up) => return scroll(app, -1),
        Action::Move(Direction::Down) => return scroll(app, 1),
        Action::Scroll(is_down) => return scroll(app, if is_down { 3 } else { -3 }),
        Action::Page(is_down) => return scroll(app, if is_down { page } else { -page }),
        Action::Edge(is_end) => return scroll(app, if is_end { i32::MAX } else { i32::MIN }),
        Action::OpenLink => return open_link(app),
        Action::NextSymbol(forward) => {
            if let Some(view) = &mut app.commit
                && let Some(Ok(patch)) = &view.patch
            {
                view.line = next_file(patch, view.line, forward).unwrap_or(view.line);
            }
        }
        Action::Click(pointer) if !reader::area(app.size).contains(pointer) => app.commit = None,
        // The name of a file leads to it.
        Action::Click(pointer) => {
            if let Some(row) = file_at(&app, pointer)
                && let Some(view) = &mut app.commit
            {
                view.line = row;
                return update(app, project, Action::Enter);
            }
        }
        Action::Enter => {
            let Some(path) = file_of_row(&app) else {
                return app;
            };
            let Some(file) = query::file_at(project, &path) else {
                return notify(app, format!("{} is not in the project now", path.display()));
            };
            let app = App {
                commit: None,
                reader: None,
                panel: None,
                ..app
            };
            return go_to(app, project, Hit::File(file));
        }
        _ => {}
    }
    app
}

/// Room of the message and the changes.
#[must_use]
pub fn body(size: Size) -> Rect {
    let inside = reader::area(size).inner(Margin::new(1, 1));
    Rect {
        y: inside.y + HEADER_ROWS,
        height: inside.height.saturating_sub(HEADER_ROWS + FOOTER_ROWS),
        ..inside
    }
}

/// Row under the pointer, if it is the name of a file.
fn file_at(app: &App, pointer: Position) -> Option<usize> {
    let body = body(app.size);
    let view = app.commit.as_ref().filter(|_| body.contains(pointer))?;
    let Some(Ok(patch)) = &view.patch else {
        return None;
    };
    let rows = rows(patch);
    let range = layout::centered(rows.len(), view.line, usize::from(body.height));
    let mut range = range.skip(usize::from(pointer.y - body.y));
    range.next().filter(|&row| is_file(&rows[row]))
}

/// Row where the changes of `about` start. The message is above, a scroll away. On the
/// whole project, the message.
fn first_about(patch: &Patch, about: &Path) -> usize {
    if about.as_os_str().is_empty() {
        return 0;
    }
    let found = rows(patch).iter().position(|row| match row {
        Row::Change(line) => {
            line.kind == PatchKind::File && Path::new(&line.text).starts_with(about)
        }
        Row::Message(_) => false,
    });
    found.unwrap_or(0)
}

fn is_file(row: &Row<'_>) -> bool {
    matches!(row, Row::Change(line) if line.kind == PatchKind::File)
}

/// Row where the next or the previous file starts.
fn next_file(patch: &Patch, line: usize, forward: bool) -> Option<usize> {
    let rows = rows(patch);
    if forward {
        (line + 1..rows.len()).find(|&index| is_file(&rows[index]))
    } else {
        (0..line).rev().find(|&index| is_file(&rows[index]))
    }
}

/// File the focused row belongs to. On the message, the first one.
fn file_of_row(app: &App) -> Option<PathBuf> {
    let view = app.commit.as_ref()?;
    let Some(Ok(patch)) = &view.patch else {
        return None;
    };
    let rows = rows(patch);
    let above = rows.iter().take(view.line + 1).rev();
    let row = above.chain(&rows).find(|row| is_file(row))?;
    match row {
        Row::Change(line) => Some(PathBuf::from(&line.text)),
        Row::Message(_) => None,
    }
}
