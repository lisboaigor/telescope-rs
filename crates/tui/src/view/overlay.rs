//! The highest plane: search, lists and keys, over a darkened screen.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use telescope_rs_core::query::{self, Hit};

use super::{commit, reader, review, row};
use crate::canvas::{self, fit, fit_path, width, write};
use crate::names;
use crate::panel::Panel;
use crate::popup;
use crate::state::dialogs::{Page, ThemePicker, ThemeRow};
use crate::state::{App, Search};
use crate::theme::{self, Theme};

/// Draws whatever is open: keys, search or list.
pub fn draw(buffer: &mut Buffer, app: &App) {
    if let Some(page) = app.help {
        draw_help(buffer, app, page);
        return;
    }
    if let Some(view) = &app.commit {
        commit::draw(buffer, app, view);
    } else if let Some(panel) = &app.panel {
        draw_panel(buffer, app, panel);
    } else if let Some(open) = &app.reader {
        reader::draw(buffer, app, open);
    } else if let Some(search) = &app.search {
        draw_search(buffer, app, search);
    }
    // What is below stays as it is, to see it with the colors of the theme in focus.
    if let Some(picker) = &app.picker {
        draw_themes(buffer, app, picker);
    }
}

fn open(buffer: &mut Buffer, app: &App, area: Rect, title: &str) -> Rect {
    let theme = &app.theme;
    let whole = buffer.area;
    canvas::dim(buffer, whole, theme);
    canvas::draw_window(
        buffer,
        area,
        title,
        None,
        true,
        theme.accents(app.few_colors),
        theme,
    )
}

/// Paints the focused row of a list.
fn light(buffer: &mut Buffer, area: Rect, y: u16, theme: &Theme) {
    let row = Rect::new(area.x, y, area.width, 1);
    buffer.set_style(row, Style::new().fg(theme.focus).bg(theme.card_focus));
}

fn draw_search(buffer: &mut Buffer, app: &App, search: &Search) {
    let theme = &app.theme;
    let Some(project) = &app.project else {
        return;
    };
    let hits = query::search(project, &search.text, usize::MAX);
    let area = popup::search(app.size);
    let inside = open(buffer, app, area, "Search");
    let (x, room) = (inside.x + 2, inside.width.saturating_sub(4));
    let text = Style::new().fg(theme.text);
    let dim = Style::new().fg(theme.dim);

    // The end of what was typed is what matters.
    let typed = format!("{}█", search.text);
    write(buffer, x, inside.y + 1, "›", Style::new().fg(theme.focus));
    write(
        buffer,
        x + 2,
        inside.y + 1,
        &fit_path(&typed, room - 2),
        text,
    );
    let divider = "─".repeat(usize::from(inside.width));
    write(
        buffer,
        inside.x,
        inside.y + 2,
        &divider,
        Style::new().fg(theme.faint),
    );

    let list = popup::results(app.size, hits.len());
    for index in list.range.clone() {
        let (hit, y) = (&hits[index], list.row_y(index));
        let kind = match hit {
            Hit::Module(_) => "module",
            Hit::Folder(_) => "folder",
            Hit::File(_) => "file",
        };
        write(buffer, x, y, kind, dim);
        let name = fit_path(&names::hit(project, *hit), room - 9);
        write(buffer, x + 9, y, &name, text);
        if index == search.selected {
            light(buffer, inside, y, theme);
        }
    }
    let status = match hits.len() {
        _ if search.text.is_empty() => "modules, folders and files, by part of the name".into(),
        0 => "nothing found".into(),
        count => format!("{count} found"),
    };
    write(buffer, x, inside.bottom() - 1, &status, dim);
}

/// Colors of the sample beside each theme.
const SAMPLE: u16 = 7;

fn draw_themes(buffer: &mut Buffer, app: &App, picker: &ThemePicker) {
    let theme = &app.theme;
    let area = popup::themes(app.size, picker);
    let accents = theme.accents(app.few_colors);
    let title = match &picker.typing {
        Some(typed) => format!("Themes › {typed}█"),
        None => picker
            .group
            .as_ref()
            .map_or_else(|| "Themes".into(), |group| format!("Themes › {group}")),
    };
    let inside = canvas::draw_window(buffer, area, &title, None, true, accents, theme);
    let tabs = popup::theme_tabs(area).into_iter();
    let tabs = tabs.map(|(tone, place)| (tone.name(), tone == picker.tone, place));
    draw_tabs(buffer, tabs, theme);
    let listed = picker.all.iter().filter(|entry| picker.has(entry)).count();
    let themes = picker.rows.iter().map(|row| match row {
        ThemeRow::Group { of, .. } => of.len(),
        ThemeRow::Theme(_) => 1,
    });
    let count = match (themes.sum::<usize>(), listed) {
        (0, _) => " nothing found ".into(),
        (found, all) if found == all => format!(" {all} "),
        (found, all) => format!(" {found} of {all} "),
    };
    let start = area.right().saturating_sub(width(&count) + 2);
    write(
        buffer,
        start,
        area.bottom().saturating_sub(1),
        &count,
        Style::new().fg(theme.dim),
    );
    let (x, room) = (inside.x + 2, inside.width.saturating_sub(4));
    let dim = Style::new().fg(theme.dim);
    let list = popup::theme_rows(app.size, picker);
    for index in list.range.clone() {
        let y = list.row_y(index);
        // A group shows the colors of one of its themes.
        let Some(entry) = picker.entry(index, &app.theme_name) else {
            continue;
        };
        let (label, detail) = match &picker.rows[index] {
            ThemeRow::Group { name, of } => (name, format!("{:>3} ›", of.len())),
            ThemeRow::Theme(_) if entry.is_own => (&entry.name, "yours".into()),
            ThemeRow::Theme(_) => (&entry.name, String::new()),
        };
        let color = if entry.theme.is_ok() {
            theme.text
        } else {
            theme.dim
        };
        let is_current = entry.name == app.theme_name;
        let name = format!("{} {label}", if is_current { "●" } else { " " });
        let name = fit(&name, room.saturating_sub(SAMPLE + 8));
        write(buffer, x, y, &name, Style::new().fg(color));
        let end = x + room.saturating_sub(SAMPLE);
        write(buffer, end.saturating_sub(7), y, &detail, dim);
        if index == picker.selected {
            light(buffer, inside, y, theme);
        }
        match &entry.theme {
            Ok(own) => {
                let colors = [
                    own.text,
                    own.focus,
                    own.outgoing,
                    own.incoming,
                    own.ok,
                    own.cycle,
                ];
                // Otherwise they would become the closest ones of the theme on the screen.
                let shown = |color| match app.few_colors {
                    true => theme::among_256(color),
                    false => color,
                };
                let row = Rect::new(end, y, SAMPLE + 1, 1);
                buffer.set_style(row, Style::new().bg(shown(own.background)));
                for (x, color) in (end + 1..).zip(colors) {
                    write(buffer, x, y, "■", Style::new().fg(shown(color)));
                }
            }
            Err(reason) => {
                let start = x + width(&name) + 2;
                let room = (x + room).saturating_sub(start);
                write(
                    buffer,
                    start,
                    y,
                    &fit(reason, room),
                    Style::new().fg(theme.cycle),
                );
            }
        }
    }
}

/// Tabs on a row, with the current one lit.
fn draw_tabs(
    buffer: &mut Buffer,
    tabs: impl Iterator<Item = (&'static str, bool, Rect)>,
    theme: &Theme,
) {
    for (name, is_current, area) in tabs {
        let style = if is_current {
            Style::new().fg(theme.background).bg(theme.focus).bold()
        } else {
            Style::new().fg(theme.soft).bg(theme.card)
        };
        write(buffer, area.x, area.y, &format!(" {name} "), style);
    }
}

fn draw_panel(buffer: &mut Buffer, app: &App, panel: &Panel) {
    let theme = &app.theme;
    let area = popup::panel(app.size, panel);
    let inside = open(buffer, app, area, &panel.title);
    let (x, room) = (inside.x + 2, inside.width.saturating_sub(4));
    let dim = Style::new().fg(theme.dim);
    if panel.tab.is_some() {
        let tabs = popup::git_tabs(area).into_iter();
        let tabs = tabs.map(|(tab, place)| (tab.name(), panel.tab == Some(tab), place));
        draw_tabs(buffer, tabs, theme);
    }
    if panel.review.is_some() {
        review::draw(buffer, app, panel, inside);
        return;
    }
    let top = popup::summary_y(app.size, panel);
    match &panel.typing {
        Some(typed) if panel.writing.is_some() => {
            write(buffer, x, top, &fit(&panel.summary, room), dim);
            let text = fit_path(&format!("› {typed}█"), room);
            write(buffer, x, top + 2, &text, Style::new().fg(theme.text));
        }
        Some(typed) if panel.narrowed.is_some() => {
            let text = format!("/{typed}█");
            write(
                buffer,
                x,
                top,
                &fit(&text, room),
                Style::new().fg(theme.text),
            );
            let shown = shown_of(panel);
            let shown = fit(&shown, room.saturating_sub(width(&text) + 4));
            write(buffer, x + width(&text) + 4, top, &shown, dim);
        }
        Some(typed) => {
            let text = format!("/{typed}█");
            let text = fit_path(&text, room);
            write(buffer, x, top, &text, Style::new().fg(theme.text));
            let help = "@person  ?file  ~change  #hash";
            if typed.is_empty() && room > width(help) + 14 {
                write(buffer, x + 4, top, &format!("message, or {help}"), dim);
            }
        }
        None => {
            let summary = match &panel.narrowed {
                Some(narrowed) => format!(
                    "filtered by “{}” · {} · esc shows all",
                    narrowed.text,
                    shown_of(panel)
                ),
                None => panel.summary.clone(),
            };
            write(buffer, x, top, &fit(&summary, room), dim);
        }
    }

    let list = popup::answers(app.size, panel);
    let range = list.range.clone();
    if range.start > 0 {
        let text = format!("↑ {} above", range.start);
        write(buffer, x, list.area.y, &text, dim);
    }
    for index in range.clone() {
        let y = list.row_y(index);
        row::draw(buffer, (x, y), room, &panel.rows[index], theme);
        if index == panel.selected && panel.rows[index].target.is_some() {
            // Only the background: the colors of the row go on saying what each piece is.
            let row = Rect::new(inside.x, y, inside.width, 1);
            buffer.set_style(row, Style::new().bg(theme.card_focus));
        }
    }
    if range.end < panel.rows.len() {
        let text = format!("… {} more", panel.rows.len() - range.end);
        write(buffer, x, list.row_y(range.end), &text, dim);
    }
}

/// `3 of 40`, for a list that is narrowed.
fn shown_of(panel: &Panel) -> String {
    let all = panel
        .narrowed
        .as_ref()
        .map_or(0, |narrowed| narrowed.all.len());
    format!("{} of {all}", panel.rows.len())
}

fn draw_help(buffer: &mut Buffer, app: &App, page: Page) {
    let theme = &app.theme;
    let area = popup::help(app.size);
    open(buffer, app, area, "Keys");
    let tabs = popup::help_tabs(area).into_iter();
    let tabs = tabs.map(|(other, place)| (other.name(), other == page, place));
    draw_tabs(buffer, tabs, theme);

    for row in popup::help_rows(app.size, page) {
        let Rect {
            x, y, width: room, ..
        } = row.area;
        if row.keys.is_empty() {
            let title = Style::new().fg(theme.focus).bold();
            write(buffer, x, y, row.text, title);
            let start = width(row.text) + 1;
            let rule = "─".repeat(usize::from(room.saturating_sub(start)));
            write(buffer, x + start, y, &rule, Style::new().fg(theme.faint));
            continue;
        }
        for (key, place) in &row.keys {
            let style = Style::new().fg(theme.text).bg(theme.card).bold();
            write(buffer, place.x, y, &format!(" {key} "), style);
        }
        let text = fit(row.text, room.saturating_sub(popup::KEYS));
        write(
            buffer,
            x + popup::KEYS,
            y,
            &text,
            Style::new().fg(theme.soft),
        );
    }
}
