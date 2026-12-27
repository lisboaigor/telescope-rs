//! The code of a file in a dialog, to walk through it.

use std::sync::Arc;

use ratatui::layout::{Margin, Rect, Size};
use telescope_rs_core::model::Outline;
use telescope_rs_core::source::Source;

use crate::state::App;
use crate::state::dialogs::Reader;
use crate::windows::content;
use crate::{canvas, files, layout, lines, motion};

/// Text on the screen: of the old version, if one is open, or of the disk. `None` before it is
/// read.
#[must_use]
pub fn source<'a>(app: &'a App, reader: &'a Reader) -> Option<Result<&'a Arc<Source>, &'a str>> {
    let source = match (&reader.past, &app.source) {
        (Some(past), _) => past.source.as_ref()?,
        (None, Some((path, source))) if *path == reader.path => source,
        _ => return None,
    };
    Some(source.as_ref().map_err(String::as_str))
}

/// Rows above the code, inside the dialog: path, facts and a divider.
pub const HEADER_ROWS: u16 = 3;
/// Rows below the code: a divider and the state.
pub const FOOTER_ROWS: u16 = 2;
/// Place of the dialog.
#[must_use]
pub fn area(size: Size) -> Rect {
    let desk = layout::desk(size);
    let width = (desk.width - desk.width / 12).min(160);
    let height = desk.height.saturating_sub(2);
    Rect {
        x: desk.x + (desk.width - width) / 2,
        y: desk.y + (desk.height - height) / 2,
        width,
        height,
    }
}

/// Rows of code that fit.
#[must_use]
pub fn rows(size: Size) -> u16 {
    area(size)
        .height
        .saturating_sub(2 + HEADER_ROWS + FOOTER_ROWS)
}

/// Width of the list of symbols, and from which width of the dialog it is beside the code.
const SYMBOLS: u16 = 32;
const SYMBOLS_FROM: u16 = 100;

/// Place of the symbols, if they are shown, and of the code, if it is. Without room for
/// both, the symbols take the place of the code.
#[must_use]
pub fn panes(size: Size, in_symbols: bool) -> (Option<Rect>, Option<Rect>) {
    let inside = area(size).inner(Margin::new(1, 1));
    let body = Rect {
        y: inside.y + HEADER_ROWS,
        height: inside.height.saturating_sub(HEADER_ROWS + FOOTER_ROWS),
        ..inside
    };
    if body.width >= SYMBOLS_FROM {
        let list = Rect {
            width: SYMBOLS,
            ..body
        };
        let code = Rect {
            x: body.x + SYMBOLS + 1,
            width: body.width - SYMBOLS - 1,
            ..body
        };
        (Some(list), Some(code))
    } else if in_symbols {
        (Some(body), None)
    } else {
        (None, Some(body))
    }
}

/// Columns of the authors.
const AUTHORS: u16 = 28;
/// Lines in sight above and below the cursor.
pub const MARGIN: usize = 3;

/// Columns beside the code: of the authors, if they are shown, and of all together.
#[must_use]
pub fn gutter(app: &App, count: usize, width: u16) -> (u16, u16) {
    let authors = if app.shows_blame && lines::blame(app).is_some() {
        AUTHORS.min(width / 3)
    } else {
        0
    };
    let digits = count.to_string().len() as u16;
    (authors, authors + 2 + digits + 2)
}

/// Cell where a character of a line is, from the beginning of the line.
#[must_use]
pub fn cell(text: &str, column: usize) -> u16 {
    let before: String = text.chars().take(column).collect();
    canvas::width(&content::plain(&before))
}

/// First line and column on the screen, for the code in `area`. They move only as much as it
/// takes to have the cursor in sight, and to its middle if the cursor went far away.
#[must_use]
pub fn corner(app: &App, reader: &Reader, area: Rect) -> (usize, u16) {
    let Some(Ok(source)) = source(app, reader) else {
        return (0, 0);
    };
    let (count, rows) = (source.lines.len(), usize::from(area.height));
    let line = reader.line;
    let margin = MARGIN.min(rows.saturating_sub(1) / 2);
    let middle = line.saturating_sub(rows / 2);
    let top = match reader.top {
        None => middle,
        Some(top) if line + rows / 2 < top || line >= top + rows + rows / 2 => middle,
        Some(top) if line < top + margin => line.saturating_sub(margin),
        Some(top) if line + margin >= top + rows => (line + margin + 1).saturating_sub(rows),
        Some(top) => top,
    };
    let room = area
        .width
        .saturating_sub(gutter(app, count, area.width).1 + 1);
    let cell = source
        .lines
        .get(line)
        .map_or(0, |text| cell(text, reader.column));
    let beside = 8.min(room / 3);
    let left = if cell < reader.left {
        cell.saturating_sub(beside)
    } else if cell >= reader.left.saturating_add(room) {
        cell.saturating_add(beside + 1).saturating_sub(room)
    } else {
        reader.left
    };
    (top.min(count.saturating_sub(rows)), left)
}

/// Place of the code, even if the symbols are over it.
#[must_use]
pub fn code_area(size: Size) -> Rect {
    panes(size, false).1.unwrap_or_default()
}

/// The dialog with the cursor on a character that exists, and with it in sight. Before the
/// text arrives nothing changes.
#[must_use]
pub fn settled(app: &App, mut reader: Reader) -> Reader {
    let Some(Ok(source)) = source(app, &reader) else {
        return reader;
    };
    let line = reader.line.min(source.lines.len().saturating_sub(1));
    let end = source.lines.get(line).map_or(0, |text| motion::end(text));
    (reader.line, reader.column) = (line, reader.column.min(end));
    let (top, left) = corner(app, &reader, code_area(app.size));
    Reader {
        top: Some(top),
        left,
        ..reader
    }
}

/// The dialog `lines` lines down, or up if negative: the text and the cursor together.
#[must_use]
pub fn rolled(app: &App, mut reader: Reader, lines: i64) -> Reader {
    let count = line_count(app, &reader).unwrap_or(0);
    let area = code_area(app.size);
    let moved = |from: usize, last: usize| {
        let to = i64::try_from(from)
            .unwrap_or(i64::MAX)
            .saturating_add(lines);
        usize::try_from(to).unwrap_or(0).min(last)
    };
    let (top, _) = corner(app, &reader, area);
    let last_top = count.saturating_sub(usize::from(area.height));
    reader.top = Some(moved(top, last_top));
    reader.line = moved(reader.line, count.saturating_sub(1));
    reader.column = reader.wanted;
    settled(app, reader)
}

/// Lines of the file, if it has been read.
pub fn line_count(app: &App, reader: &Reader) -> Option<usize> {
    source(app, reader)?.ok().map(|source| source.lines.len())
}

/// Moves `lines` lines down, or up if negative.
#[must_use]
pub fn scroll(mut app: App, lines: i32) -> App {
    if let Some(reader) = app.reader.clone() {
        app.reader = Some(rolled(&app, reader, lines.into()));
    }
    app
}

/// Symbols of the file shown, if they have arrived.
#[must_use]
pub fn outline<'a>(app: &'a App, reader: &Reader) -> Option<&'a Outline> {
    // They are of the file as it is now.
    if reader.past.is_some() {
        return None;
    }
    app.outlines
        .get(&reader.file?)
        .filter(|outline| !outline.symbols.is_empty())
}

/// The symbol a line, from 0, is in or comes after. `None` before the first one.
#[must_use]
pub fn symbol_at(outline: &Outline, line: usize) -> Option<usize> {
    let line = line as u32 + 1;
    let index = files::symbol_near(outline, line);
    let symbol = outline.symbols.get(index)?;
    (symbol.location.line <= line).then_some(index)
}

/// Where `text` is in a line, in bytes. A capital letter in `text` makes case matter.
pub fn matches_in<'a>(line: &'a str, text: &'a str) -> impl Iterator<Item = (usize, usize)> + 'a {
    let is_exact = text.chars().any(char::is_uppercase);
    line.char_indices().filter_map(move |(start, _)| {
        let mut end = start;
        let mut rest = line[start..].chars();
        for expected in text.chars() {
            let found = rest.next()?;
            let is_same = found == expected
                || (!is_exact && found.to_lowercase().eq(expected.to_lowercase()));
            if !is_same {
                return None;
            }
            end += found.len_utf8();
        }
        (end > start).then_some((start, end))
    })
}

/// Where the text to find is in a line, in bytes.
pub fn found_in<'a>(line: &'a str, reader: &'a Reader) -> impl Iterator<Item = (usize, usize)> {
    let is_edge = |letter: Option<char>| !letter.is_some_and(motion::is_word);
    matches_in(line, &reader.find).filter(move |&(start, end)| {
        !reader.is_word
            || (line[start..end] == reader.find
                && is_edge(line[..start].chars().next_back())
                && is_edge(line[end..].chars().next()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_matters_only_with_a_capital_letter() {
        let found = |line, text| matches_in(line, text).collect::<Vec<_>>();
        assert_eq!(found("Ação ação", "ação"), [(0, 6), (7, 13)]);
        assert_eq!(found("Ação ação", "Ação"), [(0, 6)]);
        assert_eq!(found("abc", ""), []);
        assert_eq!(found("abc", "bcd"), []);
    }
}
