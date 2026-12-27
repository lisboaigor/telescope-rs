//! Import graph. Reference: `docs/prototype/screens/05-imports.txt`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{boxes, shell};
use crate::state::App;

/// Every file that imports it above, the file in the center, what it imports below.
pub fn draw(buffer: &mut Buffer, area: Rect, app: &App) {
    let legend = "▲ imports it   ▼ is imported   ⇄ both";
    let inside = shell::draw_stage(buffer, area, "Import graph", legend, &app.theme);
    let graph = shell::draw_tabs(buffer, inside, app);
    boxes::draw(buffer, graph, app);
}
