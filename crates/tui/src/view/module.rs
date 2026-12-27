//! Inside a module. Reference: `docs/prototype/screens/04-module.txt`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{boxes, shell};
use crate::state::{App, Screen};

/// Who uses it, the folders of the module and what it uses.
pub fn draw(buffer: &mut Buffer, area: Rect, app: &App) {
    let (Some(project), Screen::Module { module, .. }) = (&app.project, &app.screen) else {
        return;
    };
    let title = format!("Module: {}", project.modules[module.0 as usize].name);
    let inside = shell::draw_stage(buffer, area, &title, boxes::LEGEND, &app.theme);
    boxes::draw(buffer, inside, app);
}
