//! What is inside a folder, as a graph: subfolders and files are the nodes and the
//! imports between them are the edges.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{boxes, shell};
use ratatui::text::{Line, Span};

use crate::board::Item;
use crate::state::{App, Screen};
use crate::{graph, names};

/// Room of the tabs, on the left.
const TABS: u16 = 40;

/// The folder at the top and its parts below, in layers. Only the edges of the focus.
pub fn draw(buffer: &mut Buffer, area: Rect, app: &App) {
    let (Some(project), Screen::Folders { folder, .. }) = (&app.project, &app.screen) else {
        return;
    };
    let title = format!("Folder: {}", names::place(project, *folder));
    let inside = shell::draw_stage(buffer, area, &title, boxes::LEGEND, &app.theme);
    let graph = shell::draw_tabs(buffer, inside, app);
    draw_outside(buffer, inside, app);
    boxes::draw(buffer, graph, app);
}

/// Beside the tabs, the links of the focus that are not on this graph.
fn draw_outside(buffer: &mut Buffer, area: Rect, app: &App) {
    let theme = &app.theme;
    let drawn = graph::drawn(app);
    let Some([uses, used_by]) = drawn.and_then(|(board, _)| board.outside) else {
        return;
    };
    let mut parts = vec![Span::styled("outside", theme.dim)];
    if used_by > 0 {
        parts.push(Span::styled(format!(" ▲ {used_by}"), theme.incoming));
    }
    if uses > 0 {
        parts.push(Span::styled(format!(" ▼ {uses}"), theme.outgoing));
    }
    if matches!(
        app.screen,
        Screen::Folders {
            focus: Item::File(_),
            ..
        }
    ) {
        parts.push(Span::styled(" · g shows", theme.dim));
    }
    let text = Line::from(parts);
    let room = text.width() as u16;
    // The tabs come first.
    if area.width > room + TABS {
        buffer.set_line(area.right() - room - 1, area.y, &text, room);
    }
}
