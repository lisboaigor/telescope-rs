//! The window of the review: how things stand above, the tabs, the list and, beside it, what
//! changed in the file in focus.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use telescope_rs_core::git::{PatchKind, PatchLine};

use super::row;
use crate::app::peek;
use crate::canvas::{fit, fit_path, width, write};
use crate::panel::{Panel, Row, Target};
use crate::state::App;
use crate::windows::content;
use crate::{layout, popup};

pub(super) fn draw(buffer: &mut Buffer, app: &App, panel: &Panel, inside: Rect) {
    let theme = &app.theme;
    let Some(frame) = &panel.review else {
        return;
    };
    let (x, room) = (inside.x + 2, inside.width.saturating_sub(4));
    let dim = Style::new().fg(theme.dim);
    let mut first_end = x;
    for (spans, y) in frame.head.iter().zip(inside.y..) {
        let mut at = x;
        for span in spans {
            let left = (x + room).saturating_sub(at);
            let text = fit(&span.text, left);
            write(buffer, at, y, &text, row::tone_style(span, theme));
            at += width(&text) + 1;
        }
        if y == inside.y {
            first_end = at;
        }
    }
    // What changed goes on the right of the first row, if it does not run into it.
    let at = (x + room).saturating_sub(width(&panel.summary));
    if at > first_end + 2 {
        write(buffer, at, inside.y, &panel.summary, dim);
    }
    if let Some((_, place)) = popup::review_buttons(app.size, panel).first() {
        write(buffer, x, place.y, "Decide", dim);
    }
    for (button, place) in popup::review_buttons(app.size, panel) {
        let (key, label) = popup::button_label(button);
        if place.right() > x + room {
            break;
        }
        let badge = crate::panel::Span::new(key.clone(), button.tone);
        write(
            buffer,
            place.x,
            place.y,
            &key,
            row::tone_style(&badge, theme),
        );
        let text = Style::new().fg(theme.text);
        write(buffer, place.x + width(&key), place.y, &label, text);
    }
    let tabs = popup::review_tabs(app.size, panel);
    for (index, &(part, count, place)) in tabs.iter().enumerate() {
        let style = if part == frame.part {
            Style::new().fg(theme.background).bg(theme.focus).bold()
        } else {
            Style::new().fg(theme.soft).bg(theme.card)
        };
        let label = popup::tab_label(index + 1, part, count);
        write(buffer, place.x, place.y, &label, style);
    }
    let list = popup::answers(app.size, panel);
    let line = "─".repeat(usize::from(inside.width));
    let faint = Style::new().fg(theme.faint);
    write(
        buffer,
        inside.x,
        list.area.y.saturating_sub(1),
        &line,
        faint,
    );

    let preview = popup::preview(app.size, panel);
    let room = list.area.width.saturating_sub(4);
    let range = list.range.clone();
    if range.start > 0 {
        let text = format!("↑ {} above", range.start);
        write(buffer, x, list.area.y, &text, dim);
    }
    for index in range.clone() {
        let y = list.row_y(index);
        let entry = &panel.rows[index];
        match entry.about.as_deref() {
            // Beside the changes, the row only says what stands out.
            Some(about) if preview.is_some() => {
                let short = Row {
                    text: about.short.clone(),
                    detail: about.mark.clone(),
                    ..entry.clone()
                };
                row::draw(buffer, (x, y), room, &short, theme);
            }
            _ => row::draw(buffer, (x, y), room, entry, theme),
        }
        if index == panel.selected && entry.target.is_some() {
            let lit = Rect::new(list.area.x, y, list.area.width, 1);
            buffer.set_style(lit, Style::new().bg(theme.card_focus));
        }
    }
    if range.end < panel.rows.len() {
        let text = format!("… {} more", panel.rows.len() - range.end);
        write(buffer, x, list.row_y(range.end), &text, dim);
    }
    if let Some(area) = preview {
        for y in area.y..area.bottom() {
            // Lit where the keys are.
            let color = if app.peek().is_some() {
                Style::new().fg(theme.focus)
            } else {
                faint
            };
            write(buffer, area.x - 1, y, "│", color);
        }
        if let Some(entry) = panel.rows.get(panel.selected) {
            draw_preview(buffer, app, entry, area);
        }
    }
}

/// Why to look at the file of the row, and what changed in it.
fn draw_preview(buffer: &mut Buffer, app: &App, entry: &Row, area: Rect) {
    let theme = &app.theme;
    let (x, room) = (area.x + 1, area.width.saturating_sub(2));
    let Some(Target::Patch(_, path)) = &entry.target else {
        return;
    };
    let bold = Style::new().fg(theme.text).bold();
    write(
        buffer,
        x,
        area.y,
        &fit_path(&path.display().to_string(), room),
        bold,
    );
    let mut y = area.y + 1;
    let about = entry.about.as_deref();
    for reason in about.iter().flat_map(|about| &about.why) {
        if y >= area.bottom() {
            return;
        }
        write(
            buffer,
            x,
            y,
            &fit(&reason.text, room),
            row::tone_style(reason, theme),
        );
        y += 1;
    }
    y += 1;
    let at = app.peek();
    let whole = at.is_some_and(|at| at.whole);
    let Some(lines) = peek::lines(app, path, whole) else {
        write(buffer, x, y, "asking git…", Style::new().fg(theme.dim));
        return;
    };
    let height = usize::from(area.bottom().saturating_sub(y));
    let range = match at {
        // Around the focus.
        Some(at) => layout::centered(lines.len(), at.line, height),
        // A little above the line it is about.
        None => {
            let line = about.and_then(|about| about.line);
            let found = line.and_then(|line| lines.iter().position(|it| it.number == Some(line)));
            let start = found.map_or(0, |found| found.saturating_sub(3));
            start..lines.len().min(start + height)
        }
    };
    for (index, y) in range.zip(y..area.bottom()) {
        let row = Rect::new(area.x, y, area.width, 1);
        let is_focused = at.is_some_and(|at| at.line == index);
        if is_focused {
            buffer.set_style(row, Style::new().bg(theme.card_focus));
        }
        draw_change(buffer, app, &lines[index], row, is_focused);
    }
}

fn draw_change(buffer: &mut Buffer, app: &App, line: &PatchLine, area: Rect, is_focused: bool) {
    let theme = &app.theme;
    let (sign, color, band) = match line.kind {
        PatchKind::Added => ("+", theme.ok, Some(theme.ok)),
        PatchKind::Removed => ("−", theme.cycle, Some(theme.cycle)),
        PatchKind::Hunk => (" ", theme.incoming, None),
        PatchKind::Note => (" ", theme.soft, None),
        PatchKind::Context | PatchKind::File => (" ", theme.soft, None),
    };
    if let Some(band) = band {
        buffer.set_style(area, Style::new().bg(theme.band(band, is_focused)));
    }
    let number = line.number.map(|number| number.to_string());
    let number = format!("{:>4}", number.unwrap_or_default());
    write(
        buffer,
        area.x + 1,
        area.y,
        &number,
        Style::new().fg(theme.dim),
    );
    let text = format!("{sign} {}", content::plain(&line.text));
    let text = fit(&text, area.width.saturating_sub(7));
    write(buffer, area.x + 6, area.y, &text, Style::new().fg(color));
}
