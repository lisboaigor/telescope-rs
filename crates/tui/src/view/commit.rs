//! The dialog with the message and the changes of a commit.

use std::collections::HashMap;
use std::path::Path;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use telescope_rs_core::git::{PatchKind, PatchLine};

use super::subject::color_subject;
use crate::app::git::patch::{self, Row};
use crate::ask::Shown;
use crate::canvas::{self, fit, width, write};
use crate::reader::{self, FOOTER_ROWS, HEADER_ROWS};
use crate::state::App;
use crate::state::dialogs::CommitView;
use crate::theme::Theme;
use crate::windows::content;
use crate::{layout, names};

/// Draws the dialog over a darkened screen.
pub fn draw(buffer: &mut Buffer, app: &App, view: &CommitView) {
    let theme = &app.theme;
    let area = reader::area(app.size);
    let whole = buffer.area;
    canvas::dim(buffer, whole, theme);
    let accents = theme.accents(app.few_colors);
    let title = match &view.shown {
        Shown::Commit(hash) => format!("Commit {}", names::reference(hash)),
        Shown::Changes => "Not committed".into(),
        Shown::Since(other) | Shown::Review(other) => {
            format!("Changed since {}", names::reference(other))
        }
        Shown::Pull => "Pull request".into(),
    };
    let inside = canvas::draw_window(buffer, area, &title, None, true, accents, theme);
    let (x, room) = (inside.x + 2, inside.width.saturating_sub(4));
    let dim = Style::new().fg(theme.dim);
    for y in [
        inside.y + HEADER_ROWS - 1,
        inside.bottom().saturating_sub(FOOTER_ROWS),
    ] {
        let line = "─".repeat(usize::from(inside.width));
        write(buffer, inside.x, y, &line, Style::new().fg(theme.faint));
    }
    let patch = match &view.patch {
        Some(Ok(patch)) => patch,
        other => {
            let (text, color) = match other {
                Some(Err(message)) => (message.as_str(), theme.cycle),
                _ => ("asking git…", theme.dim),
            };
            write(
                buffer,
                x,
                inside.y,
                &fit(text, room),
                Style::new().fg(color),
            );
            return;
        }
    };

    let (subject, signature) = match &patch.commit {
        Some(commit) => {
            let signature = format!("{} · ", names::signature(commit, app.now));
            (commit.subject.as_str(), signature)
        }
        None if view.shown == Shown::Changes => ("What is not committed", String::new()),
        None if view.shown == Shown::Pull => ("What it says", String::new()),
        None if matches!(view.shown, Shown::Review(_)) => {
            ("What changed, with what is not committed", String::new())
        }
        None => ("What this branch changed since they parted", String::new()),
    };
    let subject = fit(subject, room);
    let bold = Style::new().fg(theme.text).bold();
    write(buffer, x, inside.y, &subject, bold);
    color_subject(buffer, (x, inside.y), &subject, theme);
    let count = |kind| patch.lines.iter().filter(|line| line.kind == kind).count();
    let facts = format!(
        "{signature}{} · ",
        names::count(count(PatchKind::File), "file")
    );
    let mut end = x;
    let author = patch.commit.as_ref().map(|commit| commit.author.as_str());
    for (text, color) in [
        (facts, theme.dim),
        (format!("+{} ", count(PatchKind::Added)), theme.ok),
        (format!("−{}", count(PatchKind::Removed)), theme.cycle),
    ] {
        let text = fit(&text, (x + room).saturating_sub(end));
        write(buffer, end, inside.y + 1, &text, Style::new().fg(color));
        end += width(&text);
    }
    if let Some(author) = author {
        // The signature starts with the name.
        let name = fit(author, room);
        write(
            buffer,
            x,
            inside.y + 1,
            &name,
            Style::new().fg(theme.person(author)),
        );
    }

    let body = patch::body(app.size);
    let rows = patch::rows(patch);
    if rows.is_empty() {
        write(buffer, x, body.y, "nothing changed", dim);
        return;
    }
    let range = layout::centered(rows.len(), view.line, usize::from(body.height));
    let largest = patch.lines.iter().filter_map(|line| line.number).max();
    let digits = largest.map_or(1, |number| number.to_string().len());
    let marks = matches!(view.shown, Shown::Review(_)).then(|| marks(app));
    // The file of the first row in sight.
    let mut file = rows
        .iter()
        .take(range.start)
        .rev()
        .find_map(|row| match row {
            Row::Change(line) if line.kind == PatchKind::File => Some(line.text.as_str()),
            _ => None,
        });
    for (index, y) in range.zip(body.y..) {
        let is_focused = index == view.line;
        if is_focused {
            let row = Rect::new(body.x, y, body.width, 1);
            buffer.set_style(row, Style::new().bg(theme.card_focus));
        }
        match rows[index] {
            Row::Message(text) => {
                let text = fit(&content::plain(text), room);
                write(buffer, x, y, &text, Style::new().fg(theme.text));
            }
            Row::Change(line) => {
                let color = match line.kind {
                    PatchKind::Added => Some(theme.ok),
                    PatchKind::Removed => Some(theme.cycle),
                    PatchKind::Hunk => Some(theme.incoming),
                    _ => None,
                };
                if let Some(color) = color {
                    let row = Rect::new(body.x, y, body.width, 1);
                    buffer.set_style(row, Style::new().bg(theme.band(color, is_focused)));
                }
                draw_change(buffer, (x, y), room, line, digits, theme);
                if line.kind == PatchKind::Note && line.text.starts_with('✓') {
                    let row = Rect::new(body.x, y, body.width, 1);
                    buffer.set_style(row, Style::new().bg(theme.band(theme.ok, is_focused)));
                    let text = fit(&line.text, room.saturating_sub(digits as u16 + 1));
                    let style = Style::new().fg(theme.ok).bold();
                    write(buffer, x + digits as u16 + 1, y, &text, style);
                }
                if line.kind == PatchKind::File {
                    file = Some(&line.text);
                }
                let mark = marks.as_ref().and_then(|marks| {
                    let number = line.number.filter(|_| line.kind == PatchKind::Added)?;
                    marks.get(&(Path::new(file?), number))
                });
                if let Some(&(sign, is_serious)) = mark {
                    let color = if is_serious {
                        theme.cycle
                    } else {
                        theme.incoming
                    };
                    let at = body.right().saturating_sub(2);
                    write(buffer, at, y, sign, Style::new().fg(color).bold());
                }
            }
        }
    }
    let mut state = format!("row {} of {}", view.line + 1, rows.len().max(1));
    if marks.is_some() {
        state.push_str(" · space: read · ⚠ look · ○ no test ran it");
    }
    if patch.is_cut {
        state.push_str(" · too long: only the beginning");
    }
    write(buffer, x, inside.bottom().saturating_sub(1), &state, dim);
}

/// The new lines of the review that have something to say: the sign, and whether it is serious.
fn marks(app: &App) -> HashMap<(&Path, u32), (&'static str, bool)> {
    let diff = app
        .project
        .as_ref()
        .and_then(|project| project.diff.as_ref());
    let Some(review) = diff.map(|diff| &diff.review) else {
        return HashMap::new();
    };
    let coverage = review.coverage.iter().flat_map(|coverage| &coverage.missed);
    let missed = coverage.flat_map(|(path, lines)| {
        let lines = lines.iter();
        lines.map(move |&line| ((path.as_path(), line), ("○", false)))
    });
    let signals = review.signals.iter().filter_map(|signal| {
        let at = (signal.path.as_path(), signal.line?);
        Some((at, ("⚠", true)))
    });
    // A clue is worth more than a line without a test.
    missed.chain(signals).collect()
}

fn draw_change(
    buffer: &mut Buffer,
    (x, y): (u16, u16),
    room: u16,
    line: &PatchLine,
    digits: usize,
    theme: &Theme,
) {
    let (sign, style) = match line.kind {
        PatchKind::File => {
            let text = fit(&format!("▪ {}", line.text), room);
            write(buffer, x, y, &text, Style::new().fg(theme.focus).bold());
            return;
        }
        PatchKind::Hunk => (" ", Style::new().fg(theme.incoming)),
        PatchKind::Note => (" ", Style::new().fg(theme.soft)),
        PatchKind::Added => ("+", Style::new().fg(theme.ok)),
        PatchKind::Removed => ("−", Style::new().fg(theme.cycle)),
        PatchKind::Context => (" ", Style::new().fg(theme.soft)),
    };
    let number = line.number.map(|number| number.to_string());
    let number = format!("{:>digits$}", number.unwrap_or_default());
    let numbered = match line.kind {
        PatchKind::Added | PatchKind::Removed => style,
        _ => Style::new().fg(theme.dim),
    };
    write(buffer, x, y, &number, numbered);
    let text = format!("{sign} {}", content::plain(&line.text));
    let left = digits as u16 + 1;
    let text = fit(&text, room.saturating_sub(left));
    write(buffer, x + left, y, &text, style);
}
