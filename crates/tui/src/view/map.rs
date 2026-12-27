//! Module map. Reference: `docs/prototype/screens/01-map.txt`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{boxes, shell};
use crate::state::App;

/// Layers from top to bottom; only the links of the focused module.
pub fn draw(buffer: &mut Buffer, area: Rect, app: &App) {
    let title = match &app.lit {
        Some(lit) => format!("Module map · {}", lit.reason),
        None if app.heat => "Module map · heat".into(),
        None => "Module map".into(),
    };
    let inside = shell::draw_stage(buffer, area, &title, boxes::LEGEND, &app.theme);
    boxes::draw(buffer, inside, app);
}
