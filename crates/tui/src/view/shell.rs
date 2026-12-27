//! Common frame: title, corners, windows and status.

use ratatui::buffer::Buffer;
use ratatui::layout::{Margin, Rect};
use ratatui::style::Style;

use crate::action::Window;
use crate::canvas::{self, fit, fit_path, width, write};
use crate::state::App;
use crate::theme::Theme;
use crate::tiles::Tile;
use crate::{bars, windows};

/// Top bar: current path, counts and connected editor.
pub fn draw_title(buffer: &mut Buffer, area: Rect, app: &App) {
    let theme = &app.theme;
    let dim = Style::new().fg(theme.dim);
    let bright = Style::new().fg(theme.focus).bold();
    write(buffer, area.x + 1, area.y, bars::NAME, bright);
    let editor = bars::editor(app);
    let right = area.right().saturating_sub(width(editor) + 1);
    write(buffer, right, area.y, editor, dim);

    let Some(trail) = bars::trail(app) else {
        return;
    };
    let text = Style::new().fg(theme.text);
    write(buffer, trail.x, area.y, &trail.text, text);
    let x = trail.x + width(&trail.text) + 3;
    write(buffer, x, area.y, &trail.counts, dim);
}

/// Lit corners around the graph, with a title and, at the bottom, a legend. Returns the
/// inside.
pub fn draw_stage(
    buffer: &mut Buffer,
    area: Rect,
    title: &str,
    legend: &str,
    theme: &Theme,
) -> Rect {
    let light = Style::new().fg(theme.focus);
    let bottom = area.bottom().saturating_sub(1);
    let right = area.right().saturating_sub(3);
    for (x, y, corner) in [
        (area.x, area.y, "┏━━"),
        (right, area.y, "━━┓"),
        (area.x, bottom, "┗━━"),
        (right, bottom, "━━┛"),
    ] {
        write(buffer, x, y, corner, light);
    }
    let room = area.width.saturating_sub(8);
    let title = format!(" {} ", fit(title, room));
    write(buffer, area.x + 3, area.y, &title, light.bold());
    if !legend.is_empty() {
        let legend = format!(" {} ", fit(legend, room));
        write(
            buffer,
            area.x + 3,
            bottom,
            &legend,
            Style::new().fg(theme.dim),
        );
    }
    area.inner(Margin::new(1, 1))
}

/// The three views of a file, with the current one lit. Returns the room below them.
pub fn draw_tabs(buffer: &mut Buffer, area: Rect, app: &App) -> Rect {
    let theme = &app.theme;
    for tab in bars::tabs(app) {
        let style = if tab.is_current {
            Style::new().fg(theme.focus).bg(theme.card_focus).bold()
        } else {
            Style::new().fg(theme.dim).bg(theme.card)
        };
        let text = format!(" {} {} ", tab.key, tab.name);
        write(buffer, tab.area.x, tab.area.y, &text, style);
    }
    Rect {
        y: area.y + 2,
        height: area.height.saturating_sub(2),
        ..area
    }
}

/// Windows beside the graph. The chosen tile has a heavy border.
pub fn draw_windows(buffer: &mut Buffer, app: &App) {
    let theme = &app.theme;
    if app.windows.chosen == Some(Tile::Stage) {
        // It has no border, only corners: closing its sides is enough.
        let area = windows::stage(app);
        let right = area.right().saturating_sub(1);
        for y in area.y + 1..area.bottom().saturating_sub(1) {
            for x in [area.x, right] {
                write(buffer, x, y, "┃", Style::new().fg(theme.focus));
            }
        }
    }
    for placed in windows::places(app) {
        let inside = canvas::draw_window(
            buffer,
            placed.area,
            &placed.title,
            Some(placed.window.number()),
            app.windows.chosen == Some(Tile::Window(placed.window)),
            theme.accents(app.few_colors),
            theme,
        );
        let style = Style::new().fg(theme.focus).bg(theme.window);
        let y = placed.area.bottom().saturating_sub(1);
        let hints = windows::hints(app, &placed);
        for (index, (text, _, area)) in hints.iter().enumerate() {
            let (before, after) = match index {
                0 => (" ", " "),
                _ => ("· ", " "),
            };
            let text = format!("{before}{text}{after}");
            write(
                buffer,
                area.x.saturating_sub(width(before)),
                y,
                &text,
                style,
            );
        }
        if placed.window == Window::Structure && hints.is_empty() {
            let text = " click goes there ";
            let x = placed.area.right().saturating_sub(width(text) + 2);
            write(buffer, x, y, text, style);
        }
        for (y, line) in (inside.y + 1..inside.bottom()).zip(&placed.lines) {
            let room = inside.width.saturating_sub(2);
            buffer.set_line(inside.x + 1, y, line, room);
        }
    }
}

/// Last row: what the keys do here, and where to find all of them.
pub fn draw_footer(buffer: &mut Buffer, area: Rect, app: &App) {
    let theme = &app.theme;
    let (mode, color) = if app.picker.is_some() {
        (" THEMES ", theme.incoming)
    } else if app.search.is_some() {
        (" SEARCH ", theme.incoming)
    } else if app.commit.is_some() {
        (" COMMIT ", theme.ok)
    } else if app.panel.is_some() {
        ("  LIST  ", theme.ok)
    } else if app.reader.is_some() {
        ("  CODE  ", theme.ok)
    } else if app.windows.is_busy() {
        (" WINDOW ", theme.outgoing)
    } else {
        (" NORMAL ", theme.focus)
    };
    let badge = Style::new().fg(theme.background).bg(color).bold();
    write(buffer, area.x + 1, area.y, mode, badge);
    let hints = bars::hints(app);
    let end = match app.help {
        Some(_) => area.right(),
        None => hints.first().map_or(area.right(), |help| help.area.x),
    };
    let x = area.x + bars::HINTS_FROM;
    let room = end.saturating_sub(x + 1);
    if let Some(command) = &app.command {
        let text = fit_path(&format!(":{command}█"), room);
        write(buffer, x, area.y, &text, Style::new().fg(theme.text));
    } else if let Some(notice) = &app.notice {
        let style = Style::new().fg(theme.outgoing);
        write(buffer, x, area.y, &fit(notice, room), style);
    }
    for hint in hints {
        let chip = format!(" {} ", hint.keys.join(" "));
        let style = Style::new().fg(theme.focus).bg(theme.card).bold();
        write(buffer, hint.area.x, area.y, &chip, style);
        let x = hint.area.x + width(&chip) + 1;
        write(buffer, x, area.y, hint.text, Style::new().fg(theme.soft));
    }
}
