//! The code dialog: what the file is, its symbols and its code.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Widget};
use telescope_rs_core::git::{Blame, Hunk};
use telescope_rs_core::paths;
use telescope_rs_core::query;

use super::contents;
use crate::canvas::{self, fit, fit_path, width, write};
use crate::reader::{self, FOOTER_ROWS, HEADER_ROWS};
use crate::state::App;
use crate::state::dialogs::{Pending, Reader, Typing};
use crate::theme::Theme;
use crate::windows::content;
use crate::{layout, lines, names};

/// Draws the dialog over a darkened screen.
pub fn draw(buffer: &mut Buffer, app: &App, reader: &Reader) {
    let theme = &app.theme;
    let area = reader::area(app.size);
    let whole = buffer.area;
    canvas::dim(buffer, whole, theme);
    let title = reader.path.file_name().unwrap_or(reader.path.as_os_str());
    let title = title.to_string_lossy();
    let accents = theme.accents(app.few_colors);
    let inside = canvas::draw_window(buffer, area, &title, None, true, accents, theme);
    let room = inside.width.saturating_sub(4);
    let dim = Style::new().fg(theme.dim);

    draw_header(buffer, inside, app, reader);
    for y in [
        inside.y + HEADER_ROWS - 1,
        inside.bottom().saturating_sub(FOOTER_ROWS),
    ] {
        let line = "─".repeat(usize::from(inside.width));
        write(buffer, inside.x, y, &line, Style::new().fg(theme.faint));
    }
    let (symbols, code) = reader::panes(app.size, reader.in_symbols);
    if let Some(list) = symbols {
        draw_symbols(buffer, list, app, reader);
        if code.is_some() {
            for y in list.y..list.bottom() {
                write(buffer, list.right(), y, "│", Style::new().fg(theme.faint));
            }
        }
    }
    if let Some(code) = code {
        draw_code(buffer, code, app, reader);
    }

    let state = match &reader.typing {
        Some(Typing::Find) => format!("/{}█", reader.find),
        Some(Typing::Command(text)) => format!(":{text}█"),
        None => state(app, reader),
    };
    let y = inside.bottom().saturating_sub(1);
    let style = if reader.typing.is_some() {
        Style::new().fg(theme.text)
    } else {
        dim
    };
    write(buffer, inside.x + 2, y, &fit_path(&state, room), style);
    let Pending { count, prefix } = reader.pending;
    let count = count.map_or_else(String::new, |count| count.to_string());
    let waiting = format!("{count}{}", prefix.map_or_else(String::new, String::from));
    let x = inside.right().saturating_sub(width(&waiting) + 2);
    write(buffer, x, y, &waiting, Style::new().fg(theme.focus));
}

/// Where the focus is.
fn state(app: &App, reader: &Reader) -> String {
    let Some(Ok(source)) = reader::source(app, reader) else {
        return String::new();
    };
    if source.lines.is_empty() {
        return "empty file".into();
    }
    let mut state = format!(
        "line {} of {} · column {}",
        reader.line + 1,
        source.lines.len(),
        reader.column + 1
    );
    if source.is_cut {
        state.push_str(" · too large: only the beginning");
    }
    if !reader.find.is_empty() {
        state.push_str(&format!(" · “{}”", reader.find));
    }
    state
}

/// Path and facts.
fn draw_header(buffer: &mut Buffer, inside: Rect, app: &App, reader: &Reader) {
    let theme = &app.theme;
    let Some(project) = &app.project else {
        return;
    };
    let room = inside.width.saturating_sub(4);
    let path = reader.path.strip_prefix(&project.root);
    let path = paths::slashed(path.unwrap_or(&reader.path));
    let bright = Style::new().fg(theme.focus);
    write(
        buffer,
        inside.x + 2,
        inside.y,
        &fit_path(&path, room),
        bright,
    );
    let facts = match reader.file {
        _ if reader.past.is_some() => reader.past.as_ref().map_or_else(String::new, |past| {
            format!(
                "version {} of {} · {} · {}",
                past.count - past.index,
                past.count,
                names::signature(&past.commit, app.now),
                past.commit.subject
            )
        }),
        Some(file) => {
            let data = &project.files[file.0 as usize];
            let neighbors = query::neighbors(project, file);
            format!(
                "{} · imported by {} · imports {} · {}/{}d",
                names::folder_place(project, data.folder),
                neighbors.importers.len(),
                neighbors.imports.len(),
                names::count(data.commits as usize, "change"),
                app.churn_days
            )
        }
        None => "outside the project".into(),
    };
    let color = if reader.past.is_some() {
        theme.outgoing
    } else {
        theme.dim
    };
    let style = Style::new().fg(color);
    write(
        buffer,
        inside.x + 2,
        inside.y + 1,
        &fit(&facts, room),
        style,
    );
}

fn draw_symbols(buffer: &mut Buffer, area: Rect, app: &App, reader: &Reader) {
    let theme = &app.theme;
    let room = area.width.saturating_sub(3);
    let x = area.x + 2;
    let dim = Style::new().fg(theme.dim);
    let Some(outline) = reader::outline(app, reader) else {
        let text = match reader.file {
            _ if reader.past.is_some() => "the symbols are of the file on the disk".into(),
            Some(file) => contents::state(app, file).0,
            None => "no symbols".into(),
        };
        let lines = content::wrapped(&text, room, usize::from(area.height), dim);
        for (y, line) in (area.y..area.bottom()).zip(&lines) {
            buffer.set_line(x, y, line, room);
        }
        return;
    };
    let language = reader.file.zip(app.project.as_ref());
    let language = language.map(|(file, project)| {
        let language = project.files[file.0 as usize].language;
        (&project.languages, language)
    });
    let current = reader::symbol_at(outline, reader.line);
    // In the order of the file, so that the focus walks with the code.
    let range = layout::window(
        outline.symbols.len(),
        current.unwrap_or(0),
        usize::from(area.height),
    );
    let mut y = area.y;
    if range.start > 0 {
        write(buffer, x, y, &format!("↑ {} above", range.start), dim);
        y += 1;
    }
    for index in range.clone() {
        let symbol = &outline.symbols[index];
        let depth = std::iter::successors(symbol.parent, |&parent| outline.symbols[parent].parent);
        let indent = "  ".repeat(depth.count());
        let kind = language.map_or("", |(languages, language)| {
            names::kind(languages, symbol.kind, language)
        });
        let name = names::symbol(&symbol.name, symbol.kind);
        let text = fit(&format!("{indent}{kind} {name}"), room);
        let style = if Some(index) != current {
            Style::new().fg(contents::color(symbol.kind, theme))
        } else if reader.in_symbols {
            Style::new().fg(theme.focus).bg(theme.card_focus).bold()
        } else {
            Style::new().fg(theme.focus).bold()
        };
        write(buffer, x, y, &text, style);
        y += 1;
    }
    let hidden = outline.symbols.len() - range.end;
    if hidden > 0 {
        write(buffer, x, y, &format!("… {hidden} more"), dim);
    }
}

fn draw_code(buffer: &mut Buffer, area: Rect, app: &App, reader: &Reader) {
    let theme = &app.theme;
    let source = match reader::source(app, reader) {
        Some(Ok(source)) => source,
        other => {
            let (text, color) = match other {
                Some(Err(message)) => (message, theme.cycle),
                _ => ("reading…", theme.dim),
            };
            write(buffer, area.x + 2, area.y, text, Style::new().fg(color));
            return;
        }
    };
    let count = source.lines.len();
    let (first, hidden) = reader::corner(app, reader, area);
    let digits = count.to_string().len();
    let blame = lines::blame(app);
    let hunks = lines::hunks(app);
    let (authors, beside) = reader::gutter(app, count, area.width);
    let left = area.x + beside;
    let gutter = Rect {
        width: authors,
        ..area
    };
    let area = Rect {
        x: area.x + authors,
        width: area.width - authors,
        ..area
    };
    let room = area.right().saturating_sub(left + 1);
    for (index, y) in (first..count).zip(area.y..area.bottom()) {
        let is_focused = index == reader.line;
        if let Some(blame) = blame.filter(|_| authors > 0) {
            let gutter = Rect {
                y,
                height: 1,
                ..gutter
            };
            draw_author(buffer, gutter, blame, index, index == first, app.now, theme);
        }
        if is_focused {
            let row = Rect::new(area.x, y, area.width, 1);
            buffer.set_style(row, Style::new().bg(theme.card_focus));
        }
        let color = if is_focused { theme.focus } else { theme.faint };
        let number = format!("{:>digits$}", index + 1);
        write(buffer, area.x + 2, y, &number, Style::new().fg(color));
        if let Some((mark, color)) = change_mark(hunks, index + 1, theme) {
            // A mark below a line only says that something left.
            if mark != "▁" {
                let row = Rect::new(left - 2, y, area.right() + 2 - left, 1);
                buffer.set_style(row, Style::new().bg(theme.band(color, is_focused)));
            }
            write(buffer, left - 2, y, mark, Style::new().fg(color));
        }

        let row = Rect::new(left, y, room, 1);
        Paragraph::new(Line::from(content::code_spans(source, index, theme)))
            .scroll((0, hidden))
            .render(row, buffer);
        let text = &source.lines[index];
        for (start, end) in reader::found_in(text, reader) {
            let cells = |end: usize| width(&content::plain(&text[..end]));
            let from = cells(start).max(hidden) - hidden;
            let to = cells(end).max(hidden) - hidden;
            let mark = Rect::new(left + from.min(room), y, to.min(room) - from.min(room), 1);
            let style = Style::new().fg(theme.background).bg(theme.outgoing);
            buffer.set_style(mark, style);
        }
        if is_focused && !reader.in_symbols {
            let cell = reader::cell(text, reader.column).max(hidden) - hidden;
            if cell < room {
                let cursor = Rect::new(left + cell, y, 1, 1);
                let style = Style::new().fg(theme.background).bg(theme.focus);
                buffer.set_style(cursor, style);
            }
        }
        if is_focused && let Some(blame) = blame {
            let end = width(&content::plain(text)).max(hidden) - hidden + 3;
            let note = match blame.lines.get(index) {
                Some(Some(commit)) => {
                    let commit = &blame.commits[*commit];
                    format!("{} · {}", names::signature(commit, app.now), commit.subject)
                }
                _ => "not committed yet".into(),
            };
            let note = fit(&note, room.saturating_sub(end));
            let style = Style::new().fg(theme.soft).italic();
            write(buffer, left + end, y, &note, style);
        }
    }
}

/// Mark beside a line, from 1, that is not as in the last commit: added, changed or with
/// something removed below it.
fn change_mark(hunks: &[Hunk], line: usize, theme: &Theme) -> Option<(&'static str, Color)> {
    let line = u32::try_from(line).ok()?;
    hunks.iter().find_map(|hunk| {
        let ((_, before), (start, count)) = (hunk.before, hunk.after);
        match (before, count) {
            // Removed from the beginning of the file, there is no line above.
            (_, 0) => (line == start.max(1)).then_some(("▁", theme.cycle)),
            _ if !(start..start + count).contains(&line) => None,
            (0, _) => Some(("▎", theme.ok)),
            _ => Some(("▎", theme.outgoing)),
        }
    })
}

/// Author and age beside a line, only on the first one of each group with the same commit.
fn draw_author(
    buffer: &mut Buffer,
    area: Rect,
    blame: &Blame,
    index: usize,
    is_first: bool,
    now: i64,
    theme: &Theme,
) {
    let commit = blame.lines.get(index).copied().flatten();
    let above = index
        .checked_sub(1)
        .and_then(|above| blame.lines.get(above));
    if !is_first && above == Some(&commit) {
        write(
            buffer,
            area.x + 2,
            area.y,
            "│",
            Style::new().fg(theme.faint),
        );
        return;
    }
    let Some(commit) = commit.map(|commit| &blame.commits[commit]) else {
        let style = Style::new().fg(theme.outgoing);
        write(buffer, area.x + 2, area.y, "not committed", style);
        return;
    };
    // The newer, the brighter.
    let days = (now - commit.time).max(0) / (24 * 60 * 60);
    let color = match days {
        0..=7 => theme.ok,
        8..=90 => theme.soft,
        _ => theme.dim,
    };
    let age = names::ago(now, commit.time);
    let age = age.strip_suffix(" ago").unwrap_or(&age);
    let room = area.width.saturating_sub(3);
    let name = fit(&commit.author, room.saturating_sub(width(age) + 1));
    // The person has a color; the newer the commit, the more it stands out.
    let style = Style::new().fg(theme.person(&commit.author));
    let style = if color == theme.dim {
        style.dim()
    } else {
        style
    };
    write(buffer, area.x + 2, area.y, &name, style);
    let x = area.right().saturating_sub(width(age) + 1);
    write(buffer, x, area.y, age, Style::new().fg(theme.dim));
}
