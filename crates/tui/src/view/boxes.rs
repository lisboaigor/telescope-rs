//! Bands of boxes and the lines of the focused one: the drawing every graph shares.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use telescope_rs_core::model::{ModuleId, Project};
use telescope_rs_core::query;

use crate::board::{self, Board, Item, Relation, Side};
use crate::canvas::{self, Lines, Stroke};
use crate::layout::{BOX_HEIGHT, Layout, Placed};
use crate::state::{App, Screen};
use crate::theme::{self, Theme};
use crate::{graph, names, scroll};

/// What the symbols mean, for the border.
pub const LEGEND: &str = "▼ uses   ▲ is used by   ⇄ cycle   ▼▼ ▲▲ indirect";

/// Draws the boxes of the current screen in `area`, the inside of the frame.
pub fn draw(buffer: &mut Buffer, area: Rect, app: &App) {
    let theme = &app.theme;
    let Some(project) = &app.project else {
        return;
    };
    let Some((board, layout)) = graph::drawn(app) else {
        return;
    };

    let Some(extent) = scroll::extent(app) else {
        return;
    };
    let hottest = app.heat.then(|| hottest(project, &board));
    let top = extent.top(app.scroll);
    canvas::draw_scrolled(buffer, area, extent.height, top, theme, |canvas| {
        draw_labels(canvas, &board, &layout, theme);
        let lines = route(&board, &layout, theme);
        lines.draw(canvas);
        for placed in &layout.boxes {
            let lit = app.lit.as_ref().map(|lit| {
                let count = |modules: &BTreeMap<ModuleId, u32>| -> u32 {
                    let members = board::members(&board, placed.item).iter();
                    let members = members.filter_map(|item| match item {
                        Item::Module(module) => modules.get(module),
                        _ => None,
                    });
                    members.sum()
                };
                (count(&lit.modules), count(&lit.reached))
            });
            // Inside a module the folders would all look out of reach.
            let lit = lit.filter(|_| matches!(app.screen, Screen::Map { .. }));
            let shape = (layout.box_height, app.zoom.name_lines());
            draw_one(
                canvas,
                project,
                &board,
                (placed, shape),
                hottest,
                lit,
                theme,
            );
            lines.join(canvas, placed.area);
        }
    });
}

/// Color of a relation, the same for the line and for the caption.
#[must_use]
pub const fn color(relation: Relation, theme: &Theme) -> Color {
    match relation {
        Relation { cyclic: true, .. } => theme.cycle,
        Relation { uses: 1.., .. } => theme.outgoing,
        _ => theme.incoming,
    }
}

/// Lines from the focus to each related box: a trunk to the boxes above and another one to
/// those below, with a branch along each row. All of them start at the focus, so sharing a
/// stretch does not confuse who is linked to whom; if they are of different kinds, that
/// stretch is neutral.
#[must_use]
pub fn route(board: &Board, layout: &Layout, theme: &Theme) -> Lines {
    let mut lines = Lines::new(theme);
    let Some(focus) = layout.find(board.hub.unwrap_or(board.focus)) else {
        return lines;
    };
    let linked = layout.boxes.iter().filter_map(|placed| {
        let relation = *board.relations.get(&placed.item)?;
        let style = Style::new().fg(color(relation, theme));
        Some((placed, style, board::weight(board, relation)))
    });
    let linked: Vec<_> = linked.collect();
    let rows = linked.iter().map(|(placed, ..)| placed.row);
    let highest = rows.clone().min().unwrap_or(focus.row);
    let lowest = rows.max().unwrap_or(focus.row);
    let above = layout.channel(highest, focus.row, focus.center());
    let below = layout.channel(focus.row, lowest, focus.center());
    for (placed, style, weight) in linked {
        lines.weight = weight;
        match placed.row.cmp(&focus.row) {
            Ordering::Less => {
                let (from, to) = (focus.area.y - 1, placed.area.bottom());
                branch(&mut lines, above, (focus, from), (placed, to), style);
                lines.mark(focus.center(), from, Stroke::DOWN, style);
                lines.mark(placed.center(), to, Stroke::UP, style);
            }
            Ordering::Greater => {
                let (from, to) = (focus.area.bottom(), placed.area.y - 1);
                branch(&mut lines, below, (focus, from), (placed, to), style);
                lines.mark(focus.center(), from, Stroke::UP, style);
                lines.mark(placed.center(), to, Stroke::DOWN, style);
            }
            Ordering::Equal => {
                // A little to the left, to not meet the trunk.
                let aside = if layout.box_height == 1 { 1 } else { 3 };
                let (from, to) = (focus.center() - aside, placed.center() - aside);
                let y = focus.area.bottom();
                lines.horizontal(y, from, to, style);
                lines.mark(from, y, Stroke::UP, style);
                lines.mark(to, y, Stroke::UP, style);
            }
        }
    }
    lines
}

/// From one box to the other through the column `trunk`, turning on the given rows.
fn branch(
    lines: &mut Lines,
    trunk: Option<u16>,
    (focus, from): (&Placed, u16),
    (placed, to): (&Placed, u16),
    style: Style,
) {
    let trunk = trunk.unwrap_or(focus.center());
    lines.horizontal(from, focus.center(), trunk, style);
    if from != to {
        lines.vertical(trunk, from, to, style);
    }
    lines.horizontal(to, trunk, placed.center(), style);
}

fn draw_labels(canvas: &mut Buffer, board: &Board, layout: &Layout, theme: &Theme) {
    let style = Style::new().fg(theme.dim);
    let above = layout.rows.first().copied().unwrap_or_default();
    let count = board.bands.len();
    for (index, (band, &row)) in board.bands.iter().zip(&layout.bands).enumerate() {
        // Layers that share a row have one label, at the first of them.
        if index > 0 && layout.bands[index - 1] == row {
            continue;
        }
        let shared = layout.bands[index..]
            .iter()
            .take_while(|&&other| other == row);
        let top = layout.rows[row];
        let label = match shared.count() {
            1 => band.label.clone(),
            shared => {
                // The first layer is not always the first band.
                let first = board.bands.iter().position(|band| band.is_inner);
                let first = first.map_or(0, |inner| inner.saturating_sub(1));
                let inner = board.bands.iter().filter(|band| band.is_inner).count();
                let place = index - first + 1;
                board::layer_label(place, place + shared - 1, (inner + 2).min(count))
            }
        };
        canvas::write(canvas, 1, top - above, &label, style);
        if band.items.is_empty() {
            let x = (layout.width / 2).saturating_sub(2);
            canvas::write(canvas, x, top, "none", style);
        }
    }
    for &(x, y) in &layout.marks {
        canvas::write(canvas, x, y, "›", style);
    }
}

/// Changes in the most active box of the board.
fn hottest(project: &Project, board: &Board) -> u32 {
    let items = board.bands.iter().flat_map(|band| &band.items);
    items
        .map(|&item| changes(project, board, item))
        .max()
        .unwrap_or_default()
}

fn changes(project: &Project, board: &Board, item: Item) -> u32 {
    query::changes(project, &board::files_of(project, board, item))
}

fn draw_one(
    canvas: &mut Buffer,
    project: &Project,
    board: &Board,
    (placed, (box_height, name_lines)): (&Placed, (u16, usize)),
    hottest: Option<u32>,
    lit: Option<(u32, u32)>,
    theme: &Theme,
) {
    let item = placed.item;
    let relation = board.relations.get(&item).copied();
    let near = board.near.get(&item).copied();
    let title = names::card(project, board, item);
    let (own_caption, heat) = match hottest {
        Some(hottest) => {
            let changes = changes(project, board, item);
            let caption = names::count(changes as usize, "change");
            (caption, theme.heat(changes, hottest))
        }
        None => (own_caption(project, board, item), theme.dim),
    };
    let caption = match lit {
        Some((files @ 1.., _)) => format!("◉ {}", names::count(files as usize, "file")),
        Some((_, files @ 1..)) => format!("○ reaches {files}"),
        _ if hottest.is_some() => own_caption.clone(),
        _ => match (relation, board.hub, item) {
            // Every box is linked to the file: where each one is says more.
            (Some(_), Some(Item::File(hub)), Item::File(file)) => {
                let place = names::relative_place(project, hub, file);
                canvas::fit_path(&place, placed.area.width.saturating_sub(2))
            }
            (Some(relation), ..) => caption(relation),
            (None, ..) => match near {
                Some(side) => format!("{} indirect", indirect(side)),
                None => own_caption.clone(),
            },
        },
    };
    // Far away there is only the name, so the direction goes with it.
    let title = match (relation, near, placed.area.height) {
        (Some(relation), _, 1) => format!("{} {title}", arrow(relation)),
        (None, Some(side), 1) => format!("{} {title}", indirect(side)),
        _ => title,
    };
    let changes = names::count(changes(project, board, item) as usize, "change");
    // Up close, whatever the caption does not say already.
    let more = [own_caption, changes].into_iter();
    let more: Vec<String> = more.filter(|text| *text != caption).collect();

    let area = placed.area;
    let relation = match lit {
        Some((1.., _)) => Some(theme.ok),
        Some((_, 1..)) => Some(theme.outgoing),
        Some((0, 0)) => None,
        // One step further, the same color, but weaker.
        None => relation.map(|relation| color(relation, theme)).or_else(|| {
            let color = match near? {
                Side::Users => theme.incoming,
                Side::Used => theme.outgoing,
            };
            Some(theme::blend(theme.background, color, 0.5))
        }),
    };
    let is_focused = item == board.focus;
    // The line and the caption say what the item is to the focus or, with the heat on, how
    // much it changes.
    let own = match relation {
        _ if hottest.is_some() => heat,
        Some(color) => color,
        None => theme.dim,
    };
    let fill = match relation {
        _ if is_focused => theme.card_focus,
        Some(color) => theme.tinted(color),
        None => theme.card,
    };
    let line = match relation {
        _ if is_focused => theme.focus,
        None if hottest.is_none() => theme.faint,
        _ => own,
    };
    // Far away there is a fill, and the color of the selection would not be read over it.
    let is_far = area.height == 1;
    let title_color = if is_focused && !is_far {
        theme.focus
    } else {
        theme.text
    };
    let title_style = Style::new().fg(title_color);
    let detail = if is_focused { theme.text } else { own };
    let style = if is_focused {
        title_style.bold()
    } else {
        title_style
    };
    let inside = area.width.saturating_sub(2);
    let mut texts: Vec<Span<'_>> = canvas::wrap(&title, inside, name_lines)
        .into_iter()
        .map(|line| Span::styled(line, style))
        .collect();
    texts.push(Span::styled(caption, Style::new().fg(detail)));
    // Only up close: a box made taller by the name of another one says no more for that.
    if box_height > BOX_HEIGHT {
        let more = more.into_iter();
        texts.extend(more.map(|text| Span::styled(text, Style::new().fg(theme.dim))));
    }
    canvas::draw_box(canvas, area, &texts, line, fill);
}

/// What a box says when it has no link to the focus.
fn own_caption(project: &Project, board: &Board, item: Item) -> String {
    if board.groups.contains_key(&item) {
        return names::count(board::files_of(project, board, item).len(), "file");
    }
    match item {
        // In and out, counting the whole project.
        Item::File(file) => {
            let neighbors = query::neighbors(project, file);
            let (importers, imports) = (neighbors.importers.len(), neighbors.imports.len());
            format!("▲ {importers}  ▼ {imports}")
        }
        Item::Folder(folder) if board.container == Some(item) => {
            names::count(query::files_under(project, folder).len(), "file")
        }
        _ => names::count(board::files(project, item).len(), "file"),
    }
}

const fn indirect(side: Side) -> &'static str {
    match side {
        Side::Users => "▲▲",
        Side::Used => "▼▼",
    }
}

const fn arrow(relation: Relation) -> char {
    match relation {
        Relation { cyclic: true, .. } => '⇄',
        Relation { uses: 1.., .. } => '▼',
        _ => '▲',
    }
}

fn caption(relation: Relation) -> String {
    let Relation {
        uses,
        used_by,
        cyclic,
    } = relation;
    match relation {
        _ if cyclic => format!("⇄ cycle {}", uses + used_by),
        // A module and what is inside of it.
        Relation {
            uses: 1..,
            used_by: 1..,
            ..
        } => format!("▼ {uses}  ▲ {used_by}"),
        Relation { uses: 1.., .. } => format!("▼ uses {uses}"),
        _ => format!("▲ used {used_by}"),
    }
}
