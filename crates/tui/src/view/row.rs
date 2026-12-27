//! One row of a list, with its colors.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Style};

use super::subject::color_subject;
use crate::ask::Shown;
use crate::canvas::{fit, fit_path, width, write};
use crate::commit_graph::Cell;
use crate::panel::{Detail, Row, Span, Target, Tone};
use crate::theme::Theme;

pub(super) fn draw(buffer: &mut Buffer, (x, y): (u16, u16), room: u16, row: &Row, theme: &Theme) {
    // The lines of the graph take what they need, up to a third.
    let taken = draw_lead(buffer, (x, y), room / 3, &row.lead, theme);
    let mut start = if taken == 0 { 0 } else { taken + 1 };
    // A long text leaves less to the detail, which keeps at least a third.
    let free = room.saturating_sub(start);
    let left = free.saturating_sub(width(&row.text) + 2);
    let limit = left.clamp(free / 3, free * 2 / 3);
    let end = room.saturating_sub(detail_width(&row.detail).min(limit));
    draw_detail(buffer, (x + end, y), room - end, &row.detail, theme);
    for mark in &row.marks {
        let text = fit(&mark.text, end.saturating_sub(start + 1).min(room / 3));
        let mut style = tone_style(mark, theme);
        if mark.tone == Tone::Head {
            style = style.bold();
        }
        write(buffer, x + start, y, &text, style);
        start += width(&text) + 2;
    }
    let left = end.saturating_sub(start + 2);
    let (text, color) = match row.target {
        // The end of a path matters more; of a message, the beginning.
        Some(Target::Place(_)) => (fit_path(&row.text, left), theme.text),
        Some(_) => (fit(&row.text, left), theme.text),
        None => (fit(&row.text, left), theme.outgoing),
    };
    write(buffer, x + start, y, &text, Style::new().fg(color));
    match row.target {
        Some(Target::Place(_) | Target::Patch(Shown::Review(_) | Shown::Since(_), _)) => {
            dim_folder(buffer, (x + start, y), &text, theme);
        }
        Some(Target::Patch(..)) if row.detail.0.iter().any(|span| span.tone == Tone::Person) => {
            color_subject(buffer, (x + start, y), &text, theme);
        }
        Some(Target::Patch(..)) => dim_folder(buffer, (x + start, y), &text, theme),
        Some(Target::List(_) | Target::PullRequest(_)) => {
            color_subject(buffer, (x + start, y), &text, theme);
        }
        _ => {}
    }
}

fn detail_width(detail: &Detail) -> u16 {
    detail.0.iter().map(|span| width(&span.text)).sum()
}

fn draw_detail(
    buffer: &mut Buffer,
    (mut x, y): (u16, u16),
    mut room: u16,
    detail: &Detail,
    theme: &Theme,
) {
    for span in &detail.0 {
        let text = fit(&span.text, room);
        write(buffer, x, y, &text, tone_style(span, theme));
        x += width(&text);
        room = room.saturating_sub(width(&text));
    }
}

/// A badge has its color behind; the rest, on the text.
pub(super) fn tone_style(span: &Span, theme: &Theme) -> Style {
    let color = tone_color(span, theme);
    if span.tone.is_badge() {
        Style::new().bg(color).fg(theme.background).bold()
    } else {
        Style::new().fg(color)
    }
}

fn tone_color(span: &Span, theme: &Theme) -> Color {
    match span.tone {
        Tone::Plain => theme.dim,
        Tone::Person => theme.person(&span.text),
        Tone::Added | Tone::Head | Tone::Approved => theme.ok,
        Tone::Removed | Tone::Refused => theme.cycle,
        Tone::Warning | Tone::Tag | Tone::Pending => theme.outgoing,
        Tone::Neutral => theme.incoming,
        Tone::Merged => theme.keyword,
        Tone::Branch => theme.incoming,
        Tone::Remote => theme.keyword,
    }
}

/// The folders of a path say less than the name of the file.
fn dim_folder(buffer: &mut Buffer, (x, y): (u16, u16), text: &str, theme: &Theme) {
    if let Some(at) = text.rfind('/') {
        let folder = &text[..=at];
        write(buffer, x, y, folder, Style::new().fg(theme.soft));
    }
}

/// The lines of the graph, each lane in its color. Returns the columns used.
fn draw_lead(
    buffer: &mut Buffer,
    (x, y): (u16, u16),
    room: u16,
    cells: &[Cell],
    theme: &Theme,
) -> u16 {
    let colors = [
        theme.incoming,
        theme.ok,
        theme.outgoing,
        theme.focus,
        theme.keyword,
        theme.string,
    ];
    let mut used = 0;
    for (cell, column) in cells.iter().zip(0..room) {
        // What does not fit is said to be there.
        let is_cut = column + 1 == room && cells.len() > usize::from(room);
        let symbol = if is_cut { '…' } else { cell.symbol };
        let style = Style::new().fg(colors[cell.lane % colors.len()]);
        write(
            buffer,
            x + column,
            y,
            symbol.encode_utf8(&mut [0; 4]),
            style,
        );
        used = column + 1;
    }
    used
}
