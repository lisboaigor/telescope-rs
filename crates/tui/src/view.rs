//! Draws the [`App`]. Only reads the state: nothing here decides what happens.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::{Paragraph, Widget, Wrap};

use crate::layout::MIN_SIZE;
use crate::state::{App, Screen};
use crate::{canvas, layout, names, popup, windows};

pub mod boxes;
pub mod columns;
pub mod commit;
pub mod contents;
pub mod folders;
pub mod imports;
pub mod map;
pub mod module;
pub mod overlay;
pub mod reader;
mod review;
mod row;
pub mod shell;
mod subject;

/// Draws the whole screen, from the deepest plane to the highest.
pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let buffer = frame.buffer_mut();
    canvas::draw_space(buffer, area, app.few_colors, &app.theme);
    if layout::fits(area.as_size()) {
        draw_planes(buffer, app);
    } else {
        buffer.reset();
        draw_too_small(buffer, area);
    }
    if app.few_colors {
        app.theme.reduce(buffer);
    }
}

fn draw_planes(buffer: &mut Buffer, app: &App) {
    let stage = windows::stage(app);
    shell::draw_title(buffer, layout::title(app.size), app);
    match app.screen {
        Screen::Loading => draw_loading(buffer, stage, app),
        Screen::Map { .. } => map::draw(buffer, stage, app),
        Screen::Module { .. } => module::draw(buffer, stage, app),
        Screen::Imports { .. } => imports::draw(buffer, stage, app),
        Screen::Folders { .. } => folders::draw(buffer, stage, app),
        Screen::Contents { .. } => contents::draw(buffer, stage, app),
        Screen::FileColumns { .. } => columns::draw_files(buffer, stage, app),
        Screen::RelationColumns { .. } => columns::draw_relations(buffer, stage, app),
    }
    shell::draw_windows(buffer, app);
    overlay::draw(buffer, app);
    shell::draw_footer(buffer, layout::footer(app.size), app);
}

fn draw_loading(buffer: &mut Buffer, area: Rect, app: &App) {
    let theme = &app.theme;
    let (text, color) = match &app.failure {
        Some(message) => (message.clone(), theme.cycle),
        None if app.files_read == 0 => ("reading the project…".into(), theme.text),
        None => {
            let files = names::count(app.files_read, "file");
            (format!("reading the project… {files}"), theme.text)
        }
    };
    let window = popup::centered(area, 70, 8);
    let accents = theme.accents(app.few_colors);
    let inside = canvas::draw_window(buffer, window, "Project", None, true, accents, theme);
    let middle = Rect {
        y: inside.y + 2,
        height: 3,
        ..inside
    };
    Paragraph::new(text)
        .centered()
        .wrap(Wrap { trim: true })
        .style(Style::new().fg(color))
        .render(middle, buffer);
}

fn draw_too_small(buffer: &mut Buffer, area: Rect) {
    let lines = [
        "The terminal is too small.".into(),
        format!("Now:    {} × {}", area.width, area.height),
        format!("Needed: {} × {}", MIN_SIZE.width, MIN_SIZE.height),
    ];
    for (row, line) in (area.y..).zip(&lines) {
        canvas::write(buffer, area.x, row, line, Style::new());
    }
}
