//! Three-column screens. References: `09-file-columns.txt` and
//! `10-symbol-columns.txt`, in `docs/prototype/screens/`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use telescope_rs_core::model::FileId;
use telescope_rs_core::query;

use super::{contents, shell};
use crate::canvas::{Lines, fit, fit_path, width, write};
use crate::columns::{self, GAP};
use crate::state::{App, ColumnFocus, Screen};
use crate::theme::Theme;
use crate::{files, names};

/// A column: its heading and its rows.
struct Column {
    title: String,
    color: Color,
    rows: Vec<String>,
    has_paths: bool,
}

/// Who imports it, the files in the folder and what it imports.
pub fn draw_files(buffer: &mut Buffer, area: Rect, app: &App) {
    let theme = &app.theme;
    let (Some(project), Screen::FileColumns { file, focus }) = (&app.project, &app.screen) else {
        return;
    };
    let title = format!("Imports of {}", names::file(project, *file));
    let inside = shell::draw_stage(buffer, area, &title, "", &app.theme);
    let inside = shell::draw_tabs(buffer, inside, app);
    let neighbors = query::neighbors(project, *file);
    let folder = &project.folders[project.files[file.0 as usize].folder.0 as usize];
    let paths = |files: &[FileId]| -> Vec<String> {
        files
            .iter()
            .map(|&other| names::relative_path(project, *file, other))
            .collect()
    };
    let columns = [
        Column {
            has_paths: true,
            ..column("▲ Imported by", theme.incoming, paths(neighbors.importers))
        },
        column(
            &names::folder(project, folder.id),
            theme.text,
            folder
                .files
                .iter()
                .map(|&other| names::file(project, other))
                .collect(),
        ),
        Column {
            has_paths: true,
            ..column("▼ Imports", theme.outgoing, paths(neighbors.imports))
        },
    ];
    let current = folder.files.iter().position(|other| other == file);
    draw_columns(
        buffer,
        inside,
        &columns,
        current.unwrap_or(0),
        *focus,
        theme,
    );
}

/// Who calls it, the symbols of the file and what it calls.
pub fn draw_relations(buffer: &mut Buffer, area: Rect, app: &App) {
    let theme = &app.theme;
    let (Some(project), Screen::RelationColumns { symbol, focus }) = (&app.project, &app.screen)
    else {
        return;
    };
    let title = format!("Symbols: {}", names::file(project, symbol.file));
    let inside = shell::draw_stage(buffer, area, &title, "", &app.theme);
    let Some(outline) = app.outlines.get(&symbol.file) else {
        let (text, color) = contents::state(app, symbol.file);
        let text = fit(&text, inside.width);
        let x = inside.x + (inside.width - width(&text)) / 2;
        let y = inside.y + inside.height / 3;
        write(buffer, x, y, &text, Style::new().fg(color));
        return;
    };
    let language = project.files[symbol.file.0 as usize].language;
    let groups = query::symbol_groups(outline);
    let order = files::symbol_order(&groups);
    let rows = groups
        .iter()
        .flat_map(|group| {
            let head = &outline.symbols[group.head];
            let kind = names::kind(&project.languages, head.kind, language);
            let title = format!("{kind} {}", names::symbol(&head.name, head.kind));
            let members = group.members.iter().map(|member| {
                let data = &outline.symbols[member.symbol];
                let indent = "  ".repeat(member.depth + 1);
                format!(
                    "{indent}{}",
                    names::member(&project.languages, &data.name, data.kind, language)
                )
            });
            std::iter::once(title).chain(members)
        })
        .collect();
    let middle = column("Symbols of the file", theme.text, rows);

    let columns = match app.relations.get(symbol) {
        Some(relations) => {
            let [left, right] = files::sides(relations).map(|targets| {
                let rows = targets.iter();
                rows.map(|target| names::target(target, relations))
                    .collect()
            });
            let [left_title, right_title] = names::sides(relations);
            [
                column(left_title, theme.incoming, left),
                middle,
                column(right_title, theme.outgoing, right),
            ]
        }
        None => {
            let waiting = |title: &str, color| Column {
                title: title.into(),
                color,
                rows: Vec::new(),
                has_paths: false,
            };
            let text = match app.lsp_failures.get(&symbol.file) {
                Some(message) => waiting(message, theme.cycle),
                None => waiting("looking for links…", theme.dim),
            };
            [text, middle, waiting("", theme.dim)]
        }
    };
    let current = order.iter().position(|&index| index == symbol.index);
    draw_columns(
        buffer,
        inside,
        &columns,
        current.unwrap_or(0),
        *focus,
        theme,
    );
}

fn column(title: &str, color: Color, rows: Vec<String>) -> Column {
    Column {
        title: match title {
            "" => String::new(),
            title => format!("{title} ({})", rows.len()),
        },
        color,
        rows,
        has_paths: false,
    }
}

/// The columns, with lines from the sides to the `current` row of the middle one.
fn draw_columns(
    buffer: &mut Buffer,
    area: Rect,
    columns: &[Column; 3],
    current: usize,
    focus: ColumnFocus,
    theme: &Theme,
) {
    let focused = match focus {
        ColumnFocus::Left(row) => [Some(row), None, None],
        ColumnFocus::Middle => [None, Some(current), None],
        ColumnFocus::Right(row) => [None, None, Some(row)],
    };
    let counts = [0, 1, 2].map(|column: usize| columns[column].rows.len());
    let lists = columns::place(area, counts, current, focus);
    let row_y = |column: usize, index: usize| lists[column].row_y(index);
    let each = lists[0].area.width;
    let top = lists[0].area.y;
    let middle = row_y(1, current);

    let mut lines = Lines::new(theme);
    for side in [0, 2] {
        let range = lists[side].range.clone();
        let style = Style::new().fg(columns[side].color);
        // From the right edge of the left column to the middle one, and from it on.
        let start = area.x + each * if side == 0 { 1 } else { 2 } + if side == 0 { 0 } else { GAP };
        let turn = start + GAP / 2;
        let end = start + GAP - 2;
        let (near_side, near_middle) = if side == 0 {
            (start, end)
        } else {
            (end, start)
        };
        for index in range {
            let y = row_y(side, index);
            lines.horizontal(y, near_side, turn, style);
            lines.vertical(turn, y.min(middle), y.max(middle), style);
            lines.horizontal(middle, turn, near_middle, style);
        }
    }
    lines.draw(buffer);

    let dim = Style::new().fg(theme.dim);
    for (index, (column, list)) in columns.iter().zip(&lists).enumerate() {
        let (x, range) = (list.area.x, &list.range);
        let title = Style::new().fg(column.color).bold();
        write(buffer, x, area.y + 1, &fit(&column.title, each), title);
        if column.rows.is_empty() && !column.title.is_empty() && column.title.ends_with(')') {
            write(buffer, x, top, "none", dim);
        }
        if range.start > 0 {
            write(buffer, x, top, &format!("↑ {} above", range.start), dim);
        }
        for row in range.clone() {
            let text = match index {
                1 => fit(&column.rows[row], each),
                // The end of a path matters more; of a line of code, the beginning.
                _ if column.has_paths => fit_path(&column.rows[row], each),
                _ => fit(&column.rows[row], each),
            };
            let style = if focused[index] == Some(row) {
                Style::new().fg(theme.focus).bg(theme.card_focus).bold()
            } else if index == 1 && row == current {
                Style::new().fg(theme.focus)
            } else {
                Style::new().fg(theme.text)
            };
            write(buffer, x, row_y(index, row), &text, style);
        }
        if range.end < column.rows.len() {
            let hidden = column.rows.len() - range.end;
            let y = row_y(index, range.end);
            write(buffer, x, y, &format!("… {hidden} more"), dim);
        }
    }
}
