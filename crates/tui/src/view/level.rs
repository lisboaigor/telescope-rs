//! The screen of a level: the path, the focus among what is beside it, who uses it and what it
//! uses. The places are in [`crate::axis`].

use std::collections::BTreeMap;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use telescope_rs_core::model::{FileId, Project};
use telescope_rs_core::query::{self, LevelId, Levels, Neighbor, Place, Relation, Side};

use super::shell;
use crate::axis::{self, Axis, Column, Row};
use crate::canvas::{Lines, Weight, fit, fit_path, width, write};
use crate::state::{App, ColumnFocus};
use crate::theme::Theme;
use crate::{graph, names, selection};

const LEGEND: &str = "▲ uses the focus   ▼ is used by it   ⇄ both";

/// Draws the open level in `area`.
pub fn draw(buffer: &mut Buffer, area: Rect, app: &App) {
    let (Some(project), Some((levels, focus, at, pin)), Some(axis)) =
        (&app.project, selection::on_level(app), axis::axis(app))
    else {
        return;
    };
    let graph = graph::graph(app);
    let (name, legend) = match graph {
        Some(_) => ("Graph", super::graph::LEGEND),
        None => ("Map", LEGEND),
    };
    let title = match &app.lit {
        Some(lit) => format!("{name} · {}", lit.reason),
        None if app.heat => format!("{name} · heat"),
        None => name.into(),
    };
    let inside = shell::draw_stage(buffer, area, &title, legend, &app.theme);
    // Rows of text read better without the dots behind them.
    let blank = " ".repeat(usize::from(inside.width));
    for y in inside.y..inside.bottom() {
        write(buffer, inside.x, y, &blank, Style::new());
    }
    draw_path(buffer, &axis, levels, &app.theme);
    if let Some((text, area)) = &axis.pin {
        let color = match pin.map(|pin| pin.side) {
            Some(Side::Used) => app.theme.outgoing,
            _ => app.theme.incoming,
        };
        write(buffer, area.x, area.y, text, Style::new().fg(color));
    }
    if let Some(graph) = graph {
        super::graph::draw(buffer, app, project, &graph);
        if let Some(strip) = axis.strip {
            let scene = Scene {
                app,
                project,
                levels,
                hottest: None,
                held: BTreeMap::new(),
            };
            draw_strip(buffer, strip, &scene, focus);
        }
        return;
    }
    let held = pin.map(|pin| levels.holding(axis.open, pin.from, pin.side));
    let scene = Scene {
        app,
        project,
        levels,
        hottest: app.heat.then(|| hottest(project, levels, axis.open)),
        held: held.unwrap_or_default(),
    };
    draw_parts(buffer, &axis, &scene, at);
    draw_side(buffer, &axis, &scene, Side::Users, at);
    draw_side(buffer, &axis, &scene, Side::Used, at);
    if let Some(strip) = axis.strip {
        draw_strip(
            buffer,
            strip,
            &scene,
            selection::subject(app).unwrap_or(focus),
        );
    }
}

/// What every row needs.
struct Scene<'a> {
    app: &'a App,
    project: &'a Project,
    levels: &'a Levels,
    /// Changes of the most active part, with the heat on.
    hottest: Option<u32>,
    /// Parts with the links that are being followed.
    held: BTreeMap<LevelId, u32>,
}

fn changes(project: &Project, levels: &Levels, level: LevelId) -> u32 {
    let files: Vec<FileId> = levels.files(level).collect();
    query::changes(project, &files)
}

fn hottest(project: &Project, levels: &Levels, open: LevelId) -> u32 {
    let parts = levels.get(open).children.iter();
    let changes = parts.map(|&part| changes(project, levels, part));
    changes.max().unwrap_or_default()
}

fn draw_path(buffer: &mut Buffer, axis: &Axis, levels: &Levels, theme: &Theme) {
    let last = axis.steps.len().saturating_sub(1);
    for (index, (level, name, area)) in axis.steps.iter().enumerate() {
        let style = if index == last {
            Style::new().fg(theme.focus).bold()
        } else {
            Style::new().fg(theme.text)
        };
        write(buffer, area.x, area.y, name, style);
        let kind = names::place(levels.get(*level).place);
        write(buffer, area.x, area.y + 1, kind, Style::new().fg(theme.dim));
        if index < last {
            let x = area.right() + 1;
            write(buffer, x, area.y, "›", Style::new().fg(theme.dim));
        }
    }
}

/// A line of dots with a name, between two parts of a list.
fn draw_divider(buffer: &mut Buffer, area: Rect, y: u16, name: &str, theme: &Theme) {
    let faint = Style::new().fg(theme.faint);
    let dots = "┄".repeat(usize::from(area.width));
    write(buffer, area.x, y, &dots, faint);
    if !name.is_empty() {
        let name = format!(" {} ", fit(name, area.width.saturating_sub(6)));
        write(buffer, area.x + 2, y, &name, Style::new().fg(theme.dim));
    }
}

/// The heading of a column, and how many of its rows are out of sight.
fn draw_heading(
    buffer: &mut Buffer,
    column: &Column,
    axis: &Axis,
    (text, color): (&str, Color),
    theme: &Theme,
) {
    let area = column.area;
    let [above, below] = column.hidden();
    let dim = Style::new().fg(theme.dim);
    let mut room = area.width;
    if above > 0 {
        let more = format!("↑ {above} more");
        room = room.saturating_sub(width(&more) + 1);
        write(
            buffer,
            area.right() - width(&more).min(area.width),
            axis.headings,
            &more,
            dim,
        );
    }
    if below > 0 {
        let more = format!("↓ {below} more");
        write(
            buffer,
            area.right() - width(&more).min(area.width),
            area.bottom(),
            &more,
            dim,
        );
    }
    let style = Style::new().fg(color).bold();
    write(buffer, area.x, axis.headings, &fit(text, room), style);
}

/// The sign of a link, seen from the focus, and its color.
const fn sign(relation: Relation, theme: &Theme) -> (&'static str, Color) {
    match relation {
        Relation::Cycle => ("⇄", theme.cycle),
        Relation::Uses | Relation::Around => ("▼", theme.outgoing),
        Relation::UsedBy | Relation::Inside => ("▲", theme.incoming),
    }
}

fn draw_parts(buffer: &mut Buffer, axis: &Axis, scene: &Scene<'_>, at: ColumnFocus) {
    let (levels, theme) = (scene.levels, &scene.app.theme);
    let column = &axis.columns[1];
    let area = column.area;
    let open = levels.get(axis.open);
    let name = names::level(levels, axis.open);
    let heading = format!("Inside of {name} ({})", open.children.len());
    draw_heading(buffer, column, axis, (&heading, theme.text), theme);
    let neighbors = levels.neighbors(axis.focus);
    let are_named = levels.are_layers_named(axis.open);
    let names = &scene.project.layering.names;
    // What all these lines mean is said once, on the first one in sight.
    let mut layers = column.visible().map(|(_, row)| row);
    let first = layers.find(|row| matches!(row, Row::Layer(1..)));
    for (y, row) in column.visible() {
        let part = match row {
            Row::Part(part) => part,
            Row::Layer(index) => {
                let name = match names.get(index).filter(|_| are_named) {
                    Some(name) => name.as_str(),
                    None if first == Some(row) => "used by what is above",
                    None => "",
                };
                draw_divider(buffer, area, y, name, theme);
                continue;
            }
            Row::Apart => {
                draw_divider(buffer, area, y, "no link here", theme);
                continue;
            }
            Row::Linked(_) | Row::Outside => continue,
        };
        let is_focused = part == axis.focus;
        let neighbor = neighbors.iter().find(|neighbor| neighbor.level == part);
        let (mark, color) = match neighbor {
            _ if is_focused => ("▶", theme.focus),
            Some(neighbor) => sign(neighbor.relation, theme),
            None => (" ", theme.text),
        };
        let mut style = Style::new().fg(color);
        if is_focused {
            style = style.bold();
            if at == ColumnFocus::Middle {
                style = style.bg(theme.card_focus);
                let blank = " ".repeat(usize::from(area.width));
                write(buffer, area.x, y, &blank, style);
            }
        }
        write(buffer, area.x + 1, y, mark, style);
        let taken = draw_facts(buffer, area, y, scene, part, style);
        let room = area.width.saturating_sub(taken + 5);
        let name = fit(&names::title(scene.project, levels, part), room);
        write(buffer, area.x + 3, y, &name, style);
    }
}

/// What is known about a part, on the right of its row. Returns how many cells it takes.
fn draw_facts(
    buffer: &mut Buffer,
    area: Rect,
    y: u16,
    scene: &Scene<'_>,
    part: LevelId,
    style: Style,
) -> u16 {
    let (levels, theme) = (scene.levels, &scene.app.theme);
    let level = levels.get(part);
    let mut facts: Vec<(String, Color)> = Vec::new();
    if let Some(imports) = scene.held.get(&part) {
        facts.push((format!("● {imports}"), theme.keyword));
    }
    if let Some(lit) = &scene.app.lit {
        let is_file = matches!(level.place, Place::File(_));
        let text = |sign: char, count: u32| match is_file {
            true => sign.to_string(),
            false => format!("{sign} {count}"),
        };
        match (
            levels.count(part, &lit.files),
            levels.count(part, &lit.reached),
        ) {
            (files @ 1.., _) => facts.push((text('◉', files), theme.ok)),
            (0, reached @ 1..) => facts.push((text('○', reached), theme.outgoing)),
            _ => {}
        }
    }
    if let Some(hottest) = scene.hottest {
        let changes = changes(scene.project, levels, part);
        let text = names::count(changes as usize, "change");
        facts.push((text, theme.heat(changes, hottest)));
    } else if !matches!(level.place, Place::File(_)) {
        facts.push((names::count(level.files as usize, "file"), theme.dim));
    }
    let mut end = area.right().saturating_sub(1);
    let mut taken = 0;
    for (text, color) in facts.iter().rev() {
        // The name matters more.
        if taken + width(text) + 2 > area.width / 2 {
            break;
        }
        end = end.saturating_sub(width(text));
        write(buffer, end, y, text, style.fg(*color));
        end = end.saturating_sub(2);
        taken += width(text) + 2;
    }
    taken
}

fn draw_side(buffer: &mut Buffer, axis: &Axis, scene: &Scene<'_>, side: Side, at: ColumnFocus) {
    let (levels, theme) = (scene.levels, &scene.app.theme);
    let (column, title, color) = match side {
        Side::Users => (&axis.columns[0], "▲ Who uses it", theme.incoming),
        Side::Used => (&axis.columns[2], "▼ What it uses", theme.outgoing),
    };
    let linked = column.rows.iter().filter_map(|row| match row {
        Row::Linked(neighbor) => Some(neighbor),
        _ => None,
    });
    let linked: Vec<&Neighbor> = linked.collect();
    let heading = format!("{title} ({})", linked.len());
    draw_heading(buffer, column, axis, (&heading, color), theme);
    let area = column.area;
    if linked.is_empty() {
        write(
            buffer,
            area.x,
            axis.middle,
            "none",
            Style::new().fg(theme.dim),
        );
        return;
    }
    let strongest = linked.iter().map(|neighbor| neighbor.imports(side));
    let strongest = strongest.max().unwrap_or_default();
    let selected = selection::side_of(at).filter(|(other, _)| *other == side);
    let selected = selected.and_then(|(_, row)| linked.get(row).map(|it| it.level));

    let trunk = axis::trunk(axis.columns.each_ref().map(|column| column.area), side);
    let mut lines = Lines::new(theme);
    let line = Style::new().fg(color);
    let (mut from, mut to) = (axis.middle, axis.middle);
    for (y, row) in column.visible() {
        let Row::Linked(neighbor) = row else {
            draw_divider(buffer, area, y, "outside of here", theme);
            continue;
        };
        let imports = neighbor.imports(side);
        lines.weight = Weight::relative(imports, strongest);
        match side {
            Side::Users => lines.horizontal(y, area.right(), trunk, line),
            Side::Used => lines.horizontal(y, trunk, area.x - 1, line),
        }
        (from, to) = (from.min(y), to.max(y));

        let is_selected = selected == Some(neighbor.level);
        let style = if is_selected {
            Style::new().fg(theme.focus).bg(theme.card_focus).bold()
        } else {
            Style::new().fg(theme.text)
        };
        let blank = " ".repeat(usize::from(area.width));
        if is_selected {
            write(buffer, area.x, y, &blank, style);
        }
        let number = imports.to_string();
        let end = area.right().saturating_sub(width(&number) + 1);
        write(buffer, end, y, &number, style.fg(theme.dim));
        let is_cycle = neighbor.relation == Relation::Cycle;
        let mut x = area.x + 1;
        if is_cycle {
            write(buffer, x, y, "⇄", style.fg(theme.cycle));
            x += 2;
        }
        let room = end.saturating_sub(x + 1);
        let name = fit(&names::level(levels, neighbor.level), room);
        // Out of the open level, what it is in comes first.
        let parent = levels.get(neighbor.level).parent;
        let parent = parent.filter(|&parent| parent != axis.open && parent != LevelId::PROJECT);
        if let Some(parent) = parent {
            let left = room.saturating_sub(width(&name) + 3);
            if left >= 4 {
                let place = format!("{} › ", fit(&names::level(levels, parent), left));
                write(buffer, x, y, &place, style.fg(theme.dim));
                x += width(&place);
            }
        }
        write(buffer, x, y, &name, style);
    }
    lines.weight = Weight::Normal;
    if from < to {
        lines.vertical(trunk, from, to, line);
    }
    let middle = axis.columns[1].area;
    match side {
        Side::Users => lines.horizontal(axis.middle, trunk, middle.x - 1, line),
        Side::Used => lines.horizontal(axis.middle, middle.right(), trunk, line),
    }
    lines.draw(buffer);
    // Where each line arrives.
    match side {
        Side::Users => write(buffer, middle.x - 1, axis.middle, "▸", line),
        Side::Used => {
            let rows = column.visible();
            for (y, _) in rows.filter(|(_, row)| matches!(row, Row::Linked(_))) {
                write(buffer, area.x - 1, y, "▸", line);
            }
        }
    }
}

/// What is in focus, in a few words: its path, its numbers and what it says about itself.
fn draw_strip(buffer: &mut Buffer, area: Rect, scene: &Scene<'_>, level: LevelId) {
    let (app, project, levels) = (scene.app, scene.project, scene.levels);
    let theme = &app.theme;
    draw_divider(buffer, area, area.y, "", theme);
    let (x, room) = (area.x + 1, area.width.saturating_sub(2));
    let path = levels.path(level).into_iter().skip(1);
    let path: Vec<_> = path.map(|id| names::level(levels, id)).collect();
    let bold = Style::new().fg(theme.focus).bold();
    write(
        buffer,
        x,
        area.y + 1,
        &fit_path(&path.join(" › "), room),
        bold,
    );

    let data = levels.get(level);
    let files: Vec<FileId> = levels.files(level).collect();
    let changes = names::count(query::changes(project, &files) as usize, "change");
    let kind = names::place(data.place);
    let own = match data.place {
        Place::File(_) => format!("{kind} · {changes}/{}d", app.churn_days),
        _ => {
            let files = names::count(files.len(), "file");
            format!("{kind} · {files} · {changes}/{}d", app.churn_days)
        }
    };
    let total = |side| {
        let linked = levels.linked(level, side);
        let imports: u32 = linked.iter().map(|neighbor| neighbor.imports(side)).sum();
        (linked.len(), names::count(imports as usize, "import"))
    };
    let (users, by) = total(Side::Users);
    let (used, to) = total(Side::Used);
    let texts = [
        (own, theme.dim),
        (format!("▲ used by {users} ({by})"), theme.incoming),
        (format!("▼ uses {used} ({to})"), theme.outgoing),
    ];
    let mut start = x;
    for (text, color) in texts {
        let text = fit(&text, (x + room).saturating_sub(start));
        write(buffer, start, area.y + 2, &text, Style::new().fg(color));
        start += width(&text) + 3;
    }

    let summary = match data.place {
        Place::Module(module) => project.modules[module.0 as usize].summary.clone(),
        _ => None,
    };
    let last = || {
        let commit = query::recent(project, &files).last?;
        Some(format!(
            "{} · {}",
            names::signature(commit, app.now),
            commit.subject
        ))
    };
    if let Some(text) = summary.or_else(last) {
        write(
            buffer,
            x,
            area.y + 3,
            &fit(&text, room),
            Style::new().fg(theme.soft),
        );
    }
}
