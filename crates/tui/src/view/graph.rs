//! The graph of a level: a card for each folder and file, and the lines of the focused one. The
//! places are in [`crate::graph`].

use std::cmp::Ordering;

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use telescope_rs_core::model::{FileId, Project};
use telescope_rs_core::query::{self, LevelId, Levels, Neighbor, Place, Relation};

use crate::canvas::{self, Lines, Stroke, Weight, write};
use crate::graph::{Card, Graph};
use crate::state::App;
use crate::theme::{self, Theme};
use crate::{names, selection};

/// What the symbols mean, for the border.
pub const LEGEND: &str = "▼ uses   ▲ is used by   ⇄ cycle   ▼▼ ▲▲ indirect";

/// Draws the cards and the lines in the room of the graph.
pub fn draw(buffer: &mut Buffer, app: &App, project: &Project, graph: &Graph) {
    let Some((levels, _, _, pin)) = selection::on_level(app) else {
        return;
    };
    let theme = &app.theme;
    let held = pin.map(|pin| levels.holding(graph.open, pin.from, pin.side));
    let held = held.unwrap_or_default();
    let hottest = app.heat.then(|| {
        let cards = graph.cards.iter();
        let changes = cards.map(|card| changes(project, levels, card.level));
        changes.max().unwrap_or_default()
    });
    let extent = graph.extent();
    let top = extent.top(app.scroll);
    canvas::draw_scrolled(buffer, graph.room, extent.height, top, theme, |canvas| {
        for (y, label) in &graph.labels {
            write(canvas, 1, *y, label, Style::new().fg(theme.dim));
        }
        let lines = route(graph, theme);
        lines.draw(canvas);
        for card in &graph.cards {
            let scene = Scene {
                app,
                project,
                levels,
                graph,
                hottest,
                held: held.get(&card.level).copied(),
            };
            draw_card(canvas, &scene, card);
            lines.join(canvas, card.area);
        }
    });
}

const fn color(relation: Relation, theme: &Theme) -> Color {
    match relation {
        Relation::Cycle => theme.cycle,
        Relation::Uses | Relation::Around => theme.outgoing,
        Relation::UsedBy | Relation::Inside => theme.incoming,
    }
}

/// Strength of a link next to the strongest one of the focus.
fn weight(graph: &Graph, neighbor: &Neighbor) -> Weight {
    let imports = |it: &Neighbor| it.uses + it.used_by;
    let strongest = graph.relations.values().map(imports).max();
    Weight::relative(imports(neighbor), strongest.unwrap_or_default())
}

/// Lines from the focus to each linked card: a trunk to the cards above and another one to those
/// below, with a branch along each row. All of them start at the focus, so sharing a stretch does
/// not confuse who is linked to whom.
fn route(graph: &Graph, theme: &Theme) -> Lines {
    let mut lines = Lines::new(theme);
    let Some(focus) = graph.find(graph.focus) else {
        return lines;
    };
    let linked = graph.cards.iter().filter_map(|card| {
        let neighbor = graph.relations.get(&card.level)?;
        let style = Style::new().fg(color(neighbor.relation, theme));
        Some((card, style, weight(graph, neighbor)))
    });
    let linked: Vec<_> = linked.collect();
    let rows = linked.iter().map(|(card, ..)| card.row);
    let highest = rows.clone().min().unwrap_or(focus.row);
    let lowest = rows.max().unwrap_or(focus.row);
    let above = graph.channel(highest, focus.row, focus.center());
    let below = graph.channel(focus.row, lowest, focus.center());
    for (card, style, weight) in linked {
        lines.weight = weight;
        match card.row.cmp(&focus.row) {
            Ordering::Less => {
                let (from, to) = (focus.area.y - 1, card.area.bottom());
                branch(&mut lines, above, (focus, from), (card, to), style);
                lines.mark(focus.center(), from, Stroke::DOWN, style);
                lines.mark(card.center(), to, Stroke::UP, style);
            }
            Ordering::Greater => {
                let (from, to) = (focus.area.bottom(), card.area.y - 1);
                branch(&mut lines, below, (focus, from), (card, to), style);
                lines.mark(focus.center(), from, Stroke::UP, style);
                lines.mark(card.center(), to, Stroke::DOWN, style);
            }
            Ordering::Equal => {
                // A little to the left, to not meet the trunk.
                let (from, to) = (focus.center() - 3, card.center() - 3);
                let y = focus.area.bottom();
                lines.horizontal(y, from, to, style);
                lines.mark(from, y, Stroke::UP, style);
                lines.mark(to, y, Stroke::UP, style);
            }
        }
    }
    lines
}

/// From one card to the other through the column `trunk`, turning on the given rows.
fn branch(
    lines: &mut Lines,
    trunk: Option<u16>,
    (focus, from): (&Card, u16),
    (card, to): (&Card, u16),
    style: Style,
) {
    let trunk = trunk.unwrap_or(focus.center());
    lines.horizontal(from, focus.center(), trunk, style);
    if from != to {
        lines.vertical(trunk, from, to, style);
    }
    lines.horizontal(to, trunk, card.center(), style);
}

/// What every card needs.
struct Scene<'a> {
    app: &'a App,
    project: &'a Project,
    levels: &'a Levels,
    graph: &'a Graph,
    /// Changes of the most active card, with the heat on.
    hottest: Option<u32>,
    /// Imports of the link that is being followed that this card holds.
    held: Option<u32>,
}

fn changes(project: &Project, levels: &Levels, level: LevelId) -> u32 {
    let files: Vec<FileId> = levels.files(level).collect();
    query::changes(project, &files)
}

/// What a card says when it has no link to the focus.
fn own_caption(scene: &Scene<'_>, level: LevelId) -> String {
    let data = scene.levels.get(level);
    match data.place {
        Place::File(file) => {
            let neighbors = query::neighbors(scene.project, file);
            let (importers, imports) = (neighbors.importers.len(), neighbors.imports.len());
            format!("▲ {importers}  ▼ {imports}")
        }
        _ => names::count(data.files as usize, "file"),
    }
}

fn caption(neighbor: &Neighbor) -> String {
    let Neighbor { uses, used_by, .. } = *neighbor;
    match neighbor.relation {
        Relation::Cycle => format!("⇄ cycle {}", uses + used_by),
        Relation::Inside | Relation::Around => format!("▼ {uses}  ▲ {used_by}"),
        Relation::Uses => format!("▼ uses {uses}"),
        Relation::UsedBy => format!("▲ used {used_by}"),
    }
}

fn draw_card(canvas: &mut Buffer, scene: &Scene<'_>, card: &Card) {
    let (theme, level) = (&scene.app.theme, card.level);
    let neighbor = scene.graph.relations.get(&level);
    let near = scene.graph.near.get(&level).copied();
    let is_focused = level == scene.graph.focus;

    let lit = scene.app.lit.as_ref().and_then(|lit| {
        match (
            scene.levels.count(level, &lit.files),
            scene.levels.count(level, &lit.reached),
        ) {
            (files @ 1.., _) => {
                let text = format!("◉ {}", names::count(files as usize, "file"));
                Some((text, theme.ok))
            }
            (0, reached @ 1..) => Some((format!("○ reaches {reached}"), theme.outgoing)),
            _ => None,
        }
    });
    let heat = scene.hottest.map(|hottest| {
        let changes = changes(scene.project, scene.levels, level);
        let text = names::count(changes as usize, "change");
        (text, theme.heat(changes, hottest))
    });
    let linked = match (neighbor, near) {
        (Some(neighbor), _) => Some((caption(neighbor), color(neighbor.relation, theme))),
        (None, Some(is_used)) => {
            let (sign, color) = if is_used {
                ("▼▼", theme.outgoing)
            } else {
                ("▲▲", theme.incoming)
            };
            // One step further, the same color, but weaker.
            let color = theme::blend(theme.background, color, 0.5);
            Some((format!("{sign} indirect"), color))
        }
        (None, None) => None,
    };
    let (mut text, color) = match lit.or(heat).or(linked) {
        Some((text, color)) => (text, Some(color)),
        None => (own_caption(scene, level), None),
    };
    if let Some(imports) = scene.held {
        text = format!("● {imports} · {text}");
    }

    let own = color.unwrap_or(theme.dim);
    let fill = match color {
        _ if is_focused => theme.card_focus,
        Some(color) => theme.tinted(color),
        None => theme.card,
    };
    let line = match color {
        _ if is_focused => theme.focus,
        Some(color) => color,
        None => theme.faint,
    };
    let style = if is_focused {
        Style::new().fg(theme.focus).bold()
    } else {
        Style::new().fg(theme.text)
    };
    let title = names::title(scene.project, scene.levels, level);
    let mut texts: Vec<Span<'_>> = canvas::wrap(&title, card.area.width - 2, 2)
        .into_iter()
        .map(|line| Span::styled(line, style))
        .collect();
    let detail = if is_focused { theme.text } else { own };
    texts.push(Span::styled(text, Style::new().fg(detail)));
    canvas::draw_box(canvas, card.area, &texts, line, fill);
}
