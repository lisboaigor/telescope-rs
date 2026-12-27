//! Contents of the file. Reference: `docs/prototype/screens/08-contents.txt`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use telescope_rs_core::model::{FileId, Outline, Project, SymbolKind};
use telescope_rs_core::query::SymbolGroup;

use super::shell;
use crate::canvas::{self, Lines, Stroke, fit, width, write};
use crate::graph::{Plan, plan};
use crate::layout::BOX_HEIGHT;
use crate::names;
use crate::scroll::{self, Extent};
use crate::state::{App, Screen};
use crate::theme::Theme;

/// The file at the top and one card per type or function, with the members below.
pub fn draw(buffer: &mut Buffer, area: Rect, app: &App) {
    let theme = &app.theme;
    let (Some(project), Screen::Contents { symbol }) = (&app.project, &app.screen) else {
        return;
    };
    let name = names::file(project, symbol.file);
    let inside = shell::draw_stage(buffer, area, &format!("Inside {name}"), "", &app.theme);
    let body = shell::draw_tabs(buffer, inside, app);
    let outline = match app.outlines.get(&symbol.file) {
        Some(outline) if !outline.symbols.is_empty() => outline,
        _ => {
            let (text, color) = state(app, symbol.file);
            let text = fit(&text, body.width);
            let x = body.x + (body.width - width(&text)) / 2;
            write(
                buffer,
                x,
                body.y + body.height / 3,
                &text,
                Style::new().fg(color),
            );
            return;
        }
    };

    let Some(plan) = plan(app, body.width) else {
        return;
    };
    let Plan {
        groups,
        cards,
        focus,
        ..
    } = plan;
    let extent = Extent {
        height: cards.height,
        visible: body.height,
        start: scroll::centered(plan.middle, cards.height, body.height),
    };
    canvas::draw_scrolled(
        buffer,
        body,
        cards.height,
        extent.top(app.scroll),
        theme,
        |canvas| {
            let file = Rect::new(
                (body.width - 30.min(body.width)) / 2,
                0,
                30.min(body.width),
                BOX_HEIGHT,
            );
            let heads: Vec<Rect> = cards
                .places
                .iter()
                .zip(&cards.heads)
                .map(|(place, &height)| Rect { height, ..*place })
                .collect();
            let lines = feed(file, &heads, theme);
            lines.draw(canvas);

            let title = Span::styled(name.as_str(), Style::new().fg(theme.text).bold());
            let count = names::count(outline.symbols.len(), "symbol");
            let caption = Span::styled(count, Style::new().fg(theme.soft));
            canvas::draw_box(canvas, file, &[title, caption], theme.dim, theme.card);
            lines.join(canvas, file);
            for (index, (group, place)) in groups.iter().zip(&cards.places).enumerate() {
                let row = focus
                    .filter(|(group, _)| *group == index)
                    .map(|(_, row)| row);
                let card = (*place, cards.heads[index]);
                draw_group(canvas, project, outline, group, card, row, theme);
                lines.join(canvas, heads[index]);
            }
        },
    );
}

/// Lines from the file to every card. The rows after the first are fed by the left.
fn feed(file: Rect, heads: &[Rect], theme: &Theme) -> Lines {
    let mut lines = Lines::new(theme);
    let style = Style::new().fg(theme.dim);
    let middle = file.x + file.width / 2;
    let Some(first) = heads.first().map(|head| head.y - 1) else {
        return lines;
    };
    lines.vertical(middle, file.bottom(), first, style);
    for head in heads {
        let y = head.y - 1;
        let center = head.x + head.width / 2;
        if y == first {
            lines.horizontal(y, middle, center, style);
        } else {
            lines.horizontal(first, middle, 1, style);
            lines.vertical(1, first, y, style);
            lines.horizontal(y, 1, center, style);
        }
        lines.mark(center, y, Stroke::DOWN, style);
    }
    lines
}

/// Color of what a symbol is.
#[must_use]
pub const fn color(kind: SymbolKind, theme: &Theme) -> Color {
    match kind {
        SymbolKind::Struct | SymbolKind::Class | SymbolKind::Enum => theme.outgoing,
        SymbolKind::Interface | SymbolKind::TypeAlias | SymbolKind::Impl => theme.ok,
        SymbolKind::Function | SymbolKind::Method => theme.incoming,
        _ => theme.dim,
    }
}

/// A card and its members below. `focus` is the row in focus: 0 is the card.
fn draw_group(
    canvas: &mut Buffer,
    project: &Project,
    outline: &Outline,
    group: &SymbolGroup,
    (place, head_rows): (Rect, u16),
    focus: Option<usize>,
    theme: &Theme,
) {
    let language = project.files[outline.file.0 as usize].language;
    let head = &outline.symbols[group.head];
    let own = color(head.kind, theme);
    let (edge, title) = match focus {
        Some(0) => (theme.focus, theme.focus),
        _ => (own, theme.text),
    };
    let area = Rect {
        height: head_rows,
        ..place
    };
    let kind = Span::styled(
        names::kind(&project.languages, head.kind, language),
        Style::new().fg(own),
    );
    let name = names::symbol(&head.name, head.kind);
    let lines = usize::from(head_rows - BOX_HEIGHT) + 1;
    let name = canvas::wrap(&name, area.width.saturating_sub(2), lines);
    let style = Style::new().fg(title).bold();
    let mut texts = vec![kind];
    texts.extend(name.into_iter().map(|line| Span::styled(line, style)));
    canvas::draw_box(canvas, area, &texts, edge, theme.card);

    if group.members.is_empty() {
        return;
    }
    let line = Style::new().fg(theme.faint);
    let x = place.x + 2;
    if let Some(cell) = canvas.cell_mut((x, area.bottom() - 1)) {
        cell.set_char('┬');
    }
    write(canvas, x, area.bottom(), "│", line);
    let last = group.members.len() - 1;
    for ((index, member), y) in group.members.iter().enumerate().zip(area.bottom() + 1..) {
        let symbol = &outline.symbols[member.symbol];
        let branch = if index == last { "└─ " } else { "├─ " };
        write(canvas, x, y, branch, line);
        let indent = 3 + 2 * member.depth as u16;
        let room = place.width.saturating_sub(2 + indent);
        let text = names::member(&project.languages, &symbol.name, symbol.kind, language);
        let style = if focus == Some(index + 1) {
            Style::new().fg(theme.focus).bg(theme.card_focus).bold()
        } else if matches!(symbol.kind, SymbolKind::Field | SymbolKind::Variant) {
            Style::new().fg(theme.dim)
        } else {
            Style::new().fg(theme.text)
        };
        write(canvas, x + indent, y, &fit(&text, room), style);
    }
}

/// Why there are no symbols to show.
#[must_use]
pub fn state(app: &App, file: FileId) -> (String, Color) {
    let theme = &app.theme;
    if let Some(message) = app.lsp_failures.get(&file) {
        (format!("{message} · R tries again"), theme.cycle)
    } else if app.outlines.contains_key(&file) {
        ("no symbols in this file".into(), theme.dim)
    } else {
        ("reading the symbols…".into(), theme.dim)
    }
}
