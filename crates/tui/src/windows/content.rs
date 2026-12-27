//! What the windows say.

use std::ops::Range;

use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use telescope_rs_core::model::{
    FileId, FolderId, Language, Link, LspStatus, ModuleId, Project, SymbolRef, SymbolTarget,
};
use telescope_rs_core::query::Hit;
use telescope_rs_core::source::{Source, TokenKind};
use telescope_rs_core::{lsp, query};

use crate::board::{self, Item};
use crate::canvas::{fit, fit_path, width};
use crate::names;
use crate::popup::{List as Rows, Spot};
use crate::selection::Goal;
use crate::state::{App, ColumnFocus, Screen};
use crate::theme::Theme;
use crate::{files, layout, lines};

/// Cells for text in a window: the border and one cell on each side are left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    /// Columns.
    pub width: u16,
    /// Rows.
    pub rows: u16,
}

/// Cells of the bar of a link.
const BAR: usize = 10;

/// The content of a window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text {
    /// One per row.
    pub lines: Vec<Line<'static>>,
    /// The names that lead somewhere.
    pub links: Vec<Place>,
}

/// A name that leads somewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Row, from the first line.
    pub row: usize,
    /// Columns, from the first cell of text.
    pub columns: Range<u16>,
    /// Where to.
    pub goal: Goal,
}

/// A list of links.
struct List {
    title: String,
    color: Color,
    rows: Vec<Row>,
    /// Where all of them are.
    all: Option<Goal>,
}

/// A link: its other side and, between modules and folders, how strong it is.
struct Row {
    name: String,
    weight: Option<u32>,
    goal: Option<Goal>,
}

/// Title and lines of the details, in at most the rows of `space`.
#[must_use]
pub fn details(app: &App, project: &Project, space: Space) -> (String, Text) {
    if let Some(group) = &app.group {
        return about_group(app, project, group, space);
    }
    match app.screen {
        Screen::Loading => (String::new(), Text::default()),
        Screen::Map { module } => about_item(app, project, Item::Module(module), space),
        Screen::Module { focus, .. } => about_item(app, project, focus, space),
        Screen::Imports { file, .. } | Screen::FileColumns { file, .. } => {
            about_file(app, project, file, space)
        }
        Screen::Folders { folder, focus } => match focus {
            Item::File(file) => about_file(app, project, file, space),
            // The outermost folder stands for the module.
            Item::Folder(inner) if inner == folder => {
                let module = project.folders[folder.0 as usize].module;
                let is_top = board::top_folder(project, module) == folder;
                let item = if is_top { Item::Module(module) } else { focus };
                about_item(app, project, item, space)
            }
            _ => about_item(app, project, focus, space),
        },
        Screen::Contents { symbol } | Screen::RelationColumns { symbol, .. } => {
            about_symbol(app, project, symbol, space)
        }
    }
}

/// A group: what is in it.
fn about_group(app: &App, project: &Project, group: &[Item], space: Space) -> (String, Text) {
    let theme = &app.theme;
    let files = group.iter().flat_map(|&item| board::files(project, item));
    let files = names::count(files.count(), "file");
    let title = names::group(group);
    let mut lines = vec![
        Line::styled(title, Style::new().fg(theme.text).bold()),
        Line::styled(
            fit(&format!("{files} · enter opens"), space.width),
            theme.dim,
        ),
        Line::styled(fit("linked in the same way", space.width), theme.dim),
        Line::default(),
    ];
    let room = usize::from(space.rows).saturating_sub(lines.len());
    // The last row says how many are missing.
    let shown = if group.len() > room {
        room.saturating_sub(1)
    } else {
        group.len()
    };
    let first = lines.len();
    lines.extend(group[..shown].iter().map(|&item| {
        let name = format!("  {}", names::item(project, item));
        Line::styled(fit(&name, space.width), theme.text)
    }));
    if shown < group.len() {
        let hidden = group.len() - shown;
        lines.push(Line::styled(format!("  … {hidden} more"), theme.dim));
    }
    let links = group[..shown].iter().zip(first..);
    let links = links.map(|(&item, row)| Place {
        row,
        columns: 0..space.width,
        goal: Goal::Place(item.into()),
    });
    let links = links.collect();
    ("Group".into(), Text { lines, links })
}

fn about_item(app: &App, project: &Project, item: Item, space: Space) -> (String, Text) {
    let theme = &app.theme;
    let files = board::files(project, item);
    let (kind, name, uses, used_by) = match item {
        Item::File(file) => return about_file(app, project, file, space),
        Item::Module(module) => {
            let links = query::module_links(project, module);
            let row = |link: &Link<ModuleId>| Row {
                name: names::module(project, link.to).to_owned(),
                weight: Some(link.weight),
                goal: Some(Goal::Place(Hit::Module(link.to))),
            };
            let name = project.modules[module.0 as usize].name.clone();
            let uses: Vec<Row> = links.uses.iter().map(row).collect();
            (
                "Module",
                name,
                uses,
                links.used_by.iter().map(row).collect::<Vec<_>>(),
            )
        }
        Item::Folder(folder) => {
            let data = &project.folders[folder.0 as usize];
            let links = if board::top_folder(project, data.module) == folder {
                query::loose_links(project, folder)
            } else {
                query::folder_links(project, folder)
            };
            // Another module by its name; a folder of the same one as `./name`.
            let row = |link: &Link<FolderId>| Row {
                name: match project.folders[link.to.0 as usize].module {
                    other if other != data.module => names::module(project, other).to_owned(),
                    _ => format!("./{}", names::folder(project, link.to)),
                },
                weight: Some(link.weight),
                goal: Some(Goal::Place(
                    match project.folders[link.to.0 as usize].module {
                        other if other != data.module => Hit::Module(other),
                        _ => Hit::Folder(link.to),
                    },
                )),
            };
            (
                "Folder",
                format!("{}/", data.path.display()),
                links.uses.iter().map(row).collect(),
                links.used_by.iter().map(row).collect(),
            )
        }
    };
    let changes = query::changes(project, &files) as usize;
    let summary = format!(
        "{} · {}/{}d",
        names::count(files.len(), "file"),
        names::count(changes, "change"),
        app.churn_days
    );
    let mut lines = vec![
        Line::styled(
            fit_path(&name, space.width),
            Style::new().fg(theme.text).bold(),
        ),
        Line::styled(fit(&summary, space.width), theme.dim),
    ];
    lines.extend(recent(app, project, &files, space.width));
    if let Item::Module(module) = item {
        let module = &project.modules[module.0 as usize];
        if let Some(summary) = &module.summary {
            lines.extend(wrapped(summary, space.width, 3, theme.text));
        }
        if !module.offers.is_empty() {
            let offers = format!("offers {}", module.offers.join(", "));
            lines.extend(wrapped(&offers, space.width, 2, theme.dim));
        }
    }
    lines.push(Line::default());
    // The screen of the module has everyone.
    let all = match item {
        Item::Module(module) => Some(Goal::Place(Hit::Module(module))),
        Item::Folder(_) | Item::File(_) => None,
    };
    let lists = [
        list("▼ Uses", theme.outgoing, uses, all),
        list("▲ Used by", theme.incoming, used_by, all),
    ];
    (kind.into(), with_lists(lines, &lists, space, theme))
}

/// Last commit on the files and, if there are several, who works on them.
fn recent(app: &App, project: &Project, files: &[FileId], room: u16) -> Vec<Line<'static>> {
    let theme = &app.theme;
    let recent = query::recent(project, files);
    let Some(last) = recent.last else {
        return Vec::new();
    };
    let last = format!("{} · {}", names::signature(last, app.now), last.subject);
    let mut lines = vec![Line::styled(fit(&last, room), Style::new().fg(theme.soft))];
    if recent.authors.len() > 1 {
        let authors = format!("by {}", names::authors(&recent.authors));
        lines.push(Line::styled(fit(&authors, room), theme.dim));
    }
    lines
}

fn about_file(app: &App, project: &Project, file: FileId, space: Space) -> (String, Text) {
    let theme = &app.theme;
    let data = &project.files[file.0 as usize];
    let neighbors = query::neighbors(project, file);
    let row = |&other: &FileId| Row {
        name: names::relative_path(project, file, other),
        weight: None,
        goal: Some(Goal::Place(Hit::File(other))),
    };
    let changes = names::count(data.commits as usize, "change");
    let mut lines = vec![
        Line::styled(
            fit(&names::file(project, file), space.width),
            Style::new().fg(theme.text).bold(),
        ),
        Line::styled(
            fit_path(&data.path.display().to_string(), space.width),
            theme.dim,
        ),
        Line::styled(format!("{changes}/{}d", app.churn_days), theme.dim),
    ];
    lines.extend(recent(app, project, &[file], space.width));
    lines.push(Line::default());
    let lists = [
        list(
            "▲ Imported by",
            theme.incoming,
            neighbors.importers.iter().map(row).collect(),
            Some(Goal::Imports(file)),
        ),
        list(
            "▼ Imports",
            theme.outgoing,
            neighbors.imports.iter().map(row).collect(),
            Some(Goal::Imports(file)),
        ),
    ];
    ("File".into(), with_lists(lines, &lists, space, theme))
}

/// Who wrote the lines of the symbol in focus: the last commit there and, if there are several,
/// the people.
fn authors_of_symbol(app: &App, room: u16) -> Vec<Line<'static>> {
    let theme = &app.theme;
    let (Some(blame), Some((from, to))) = (lines::blame(app), lines::lines_in_focus(app)) else {
        return Vec::new();
    };
    let (last, authors) = blame.between(from, to);
    let Some(last) = last else {
        return vec![Line::styled("not committed yet", theme.outgoing)];
    };
    let last = format!("{} · {}", names::signature(last, app.now), last.subject);
    let mut lines = vec![Line::styled(fit(&last, room), Style::new().fg(theme.soft))];
    if authors.len() > 1 {
        let authors = format!("lines by {}", names::authors(&authors));
        lines.push(Line::styled(fit(&authors, room), theme.dim));
    }
    lines
}

fn about_symbol(app: &App, project: &Project, symbol: SymbolRef, space: Space) -> (String, Text) {
    let theme = &app.theme;
    let title = "Symbol".to_owned();
    let language = project.files[symbol.file.0 as usize].language;
    let Some(data) = app
        .outlines
        .get(&symbol.file)
        .and_then(|outline| outline.symbols.get(symbol.index))
    else {
        let lines = vec![Line::styled("nothing in focus", theme.dim)];
        return (title, lines.into());
    };
    let kind = names::kind(&project.languages, data.kind, language);
    // Its notice takes two rows below the lists.
    let is_reading = is_indexing(app, language);
    let mut lines = vec![
        Line::styled(
            fit(&names::symbol(&data.name, data.kind), space.width),
            Style::new().fg(theme.text).bold(),
        ),
        Line::styled(format!("{kind} · line {}", data.location.line), theme.dim),
    ];
    lines.extend(authors_of_symbol(app, space.width));
    lines.push(Line::default());
    let mut text = Text::from(lines);
    if let Some(relations) = app.relations.get(&symbol) {
        let lists: Vec<List> = files::sides(relations)
            .into_iter()
            .zip(names::sides(relations))
            .zip([theme.incoming, theme.outgoing])
            .zip([ColumnFocus::Left, ColumnFocus::Right])
            .filter(|(((_, title), _), _)| !title.is_empty())
            .map(|(((targets, title), color), side)| {
                let row = |(index, target): (usize, &SymbolTarget)| Row {
                    name: fit(&names::target(target, relations), space.width - 2),
                    weight: None,
                    goal: Some(Goal::Relation(side(index))),
                };
                let rows = targets.iter().enumerate().map(row).collect();
                let all = Goal::Relation(ColumnFocus::Middle);
                list(title, color, rows, Some(all))
            })
            .collect();
        let space = Space {
            rows: space.rows.saturating_sub(if is_reading { 2 } else { 0 }),
            ..space
        };
        text = with_lists(text.lines, &lists, space, theme);
    } else if let Some(message) = app.lsp_failures.get(&symbol.file) {
        text.lines.push(Line::styled(
            fit(message, space.width),
            Style::new().fg(theme.cycle),
        ));
    } else {
        text.lines
            .push(Line::styled("looking for links…", theme.dim));
    }
    if is_reading {
        text.lines.push(Line::default());
        text.lines.push(Line::styled(
            "Still reading: links may be missing",
            Style::new().fg(theme.outgoing),
        ));
    }
    (title, text)
}

/// Whether the server of the language has not finished reading the project.
#[must_use]
pub fn is_indexing(app: &App, language: Language) -> bool {
    matches!(
        app.lsp.get(&lsp::shared(language)),
        Some(LspStatus::Starting | LspStatus::Indexing)
    )
}

fn list(title: &str, color: Color, rows: Vec<Row>, all: Option<Goal>) -> List {
    List {
        title: format!("{title} ({})", rows.len()),
        color,
        rows,
        all,
    }
}

impl From<Vec<Line<'static>>> for Text {
    fn from(lines: Vec<Line<'static>>) -> Self {
        Self {
            lines,
            links: Vec::new(),
        }
    }
}

fn with_lists(lines: Vec<Line<'static>>, lists: &[List], space: Space, theme: &Theme) -> Text {
    let mut text = Text::from(lines);
    push_lists(&mut text, lists, space, theme);
    text
}

/// Adds the lists below what is already in `text`, up to the rows of `space` in all. The
/// shorter ones give their spare rows to the others.
fn push_lists(text: &mut Text, lists: &[List], space: Space, theme: &Theme) {
    if space.width >= WIDE && lists.len() > 1 {
        push_side_by_side(text, lists, space, theme);
        return;
    }
    // Each list has a heading, and an empty row separates it from the next one.
    let frame = text.lines.len() + (lists.len() * 2).saturating_sub(1);
    let mut left = usize::from(space.rows).saturating_sub(frame);
    for (index, list) in lists.iter().enumerate() {
        if index > 0 {
            text.lines.push(Line::default());
        }
        let after: usize = lists[index + 1..]
            .iter()
            .map(|list| list.rows.len().max(1))
            .sum();
        let share = left / (lists.len() - index);
        let room = share.max(left.saturating_sub(after));
        let count = list.rows.len().max(1).min(room);
        left -= count;
        text.lines
            .push(Line::styled(list.title.clone(), list.color));
        push_rows(text, list, count, space.width, theme);
    }
}

/// From this width on, the lists go side by side.
const WIDE: u16 = 64;

fn push_side_by_side(text: &mut Text, lists: &[List], space: Space, theme: &Theme) {
    let each = space.width / lists.len() as u16;
    let first = text.lines.len();
    let rows = usize::from(space.rows).saturating_sub(first);
    let mut joined: Vec<Line> = Vec::new();
    for (index, list) in lists.iter().enumerate() {
        let mut column = Text::from(vec![Line::styled(list.title.clone(), list.color)]);
        let count = list.rows.len().max(1).min(rows.saturating_sub(1));
        push_rows(&mut column, list, count, each - 2, theme);
        let start = each * index as u16;
        text.links
            .extend(column.links.into_iter().map(|link| Place {
                row: first + link.row,
                columns: start + link.columns.start..start + link.columns.end,
                ..link
            }));
        for (row, line) in column.lines.into_iter().enumerate() {
            if joined.len() <= row {
                joined.push(Line::default());
            }
            let padding = usize::from(start).saturating_sub(joined[row].width());
            joined[row].push_span(" ".repeat(padding));
            // The color of a line is not in its pieces.
            let style = line.style;
            let spans = line.spans.into_iter();
            joined[row]
                .spans
                .extend(spans.map(|span| Span::styled(span.content, style.patch(span.style))));
        }
    }
    joined.truncate(rows);
    text.lines.append(&mut joined);
}

/// Text in at most `rows` rows, broken between words.
pub(crate) fn wrapped(
    text: &str,
    room: u16,
    rows: usize,
    style: impl Into<Style>,
) -> Vec<Line<'static>> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if width(line) + 1 + width(word) <= room => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    let is_cut = lines.len() > rows;
    lines.truncate(rows);
    if let Some(last) = lines.last_mut().filter(|_| is_cut) {
        last.push('…');
        while width(last) > room {
            last.truncate(last.trim_end_matches('…').len());
            last.pop();
            last.push('…');
        }
    }
    let style = style.into();
    let lines = lines.into_iter();
    lines
        .map(|line| Line::styled(fit(&line, room), style))
        .collect()
}

/// Exactly `count` rows.
fn push_rows(text: &mut Text, list: &List, count: usize, width: u16, theme: &Theme) {
    if count == 0 {
        return;
    }
    if list.rows.is_empty() {
        text.lines.push(Line::styled("  none", theme.dim));
        return;
    }
    let shown = if list.rows.len() > count {
        count - 1
    } else {
        count
    };
    let largest = list.rows.iter().filter_map(|row| row.weight).max();
    let mut link = |row: usize, goal: Option<Goal>| {
        let place = goal.map(|goal| Place {
            row,
            columns: 0..width,
            goal,
        });
        text.links.extend(place);
    };
    let first = text.lines.len();
    for (row, y) in list.rows[..shown].iter().zip(first..) {
        link(y, row.goal);
        text.lines.push(match (row.weight, largest) {
            (Some(weight), Some(largest)) => {
                weighted(&row.name, weight, largest, list.color, width, theme)
            }
            _ => Line::styled(format!("  {}", fit_path(&row.name, width - 2)), theme.text),
        });
    }
    if shown < list.rows.len() {
        link(first + shown, list.all);
        let hidden = list.rows.len() - shown;
        text.lines
            .push(Line::styled(format!("  … {hidden} more"), theme.dim));
    }
}

/// Name, bar relative to the largest of the list, and number.
fn weighted(
    name: &str,
    weight: u32,
    largest: u32,
    color: Color,
    space: u16,
    theme: &Theme,
) -> Line<'static> {
    let number = weight.to_string();
    let taken = 2 + BAR as u16 + 2 + width(&number).max(4);
    let room = space - taken;
    let name = fit(name, room);
    let padding = usize::from(room - width(&name)) + 1;
    let filled = (weight as usize * BAR).div_ceil(largest.max(1) as usize);
    Line::from(vec![
        Span::styled(format!("  {name}{}", " ".repeat(padding)), theme.text),
        Span::styled("━".repeat(filled), Style::new().fg(color)),
        Span::styled("─".repeat(BAR - filled), Style::new().fg(theme.faint)),
        Span::styled(format!("{number:>5}"), theme.dim),
    ])
}

/// Last messages.
#[must_use]
pub fn activity(app: &App, space: Space) -> Vec<Line<'static>> {
    let theme = &app.theme;
    if app.log.is_empty() {
        return vec![Line::styled("· nothing yet", theme.dim)];
    }
    let color = |line: &str| match line.chars().next() {
        Some('✓') => theme.ok,
        Some('✗') => theme.cycle,
        _ => theme.dim,
    };
    let hidden = app.log.len().saturating_sub(usize::from(space.rows));
    app.log[hidden..]
        .iter()
        .map(|line| Line::styled(fit(line, space.width), color(line)))
        .collect()
}

/// The subfolder or file under the pointer, with the list of the folder in `area`. On the count
/// of what is hidden, one of those.
#[must_use]
pub fn entry_at(app: &App, project: &Project, area: Rect, pointer: Position) -> Option<Hit> {
    let (folder, focus) = listed(app, project)?;
    let entries = query::parts(project, folder);
    let mut items = entries.iter().map(|&entry| Item::from(entry));
    let focus = items.position(|entry| entry == focus).unwrap_or(0);
    let (Spot::Row(index) | Spot::Hidden(index)) =
        Rows::new(area, entries.len(), focus).at(pointer)?;
    Some(Item::from(entries[index]).into())
}

/// The folder in the list, and what is in focus there.
fn listed(app: &App, project: &Project) -> Option<(FolderId, Item)> {
    match app.screen {
        Screen::Folders { folder, focus } => Some((folder, focus)),
        _ => {
            let file = crate::selection::current_file(project, &app.screen)?;
            Some((project.files[file.0 as usize].folder, Item::File(file)))
        }
    }
}

/// Title and rows of the list of the folder.
#[must_use]
pub fn folder(app: &App, project: &Project, space: Space) -> (String, Vec<Line<'static>>) {
    let theme = &app.theme;
    let Some((folder, focus)) = listed(app, project) else {
        return (String::new(), Vec::new());
    };
    let entries: Vec<Item> = query::parts(project, folder)
        .into_iter()
        .map(Item::from)
        .collect();
    let room = space.width;
    let position = entries.iter().position(|&entry| entry == focus);
    let lines = windowed(
        entries.len(),
        position.unwrap_or(0),
        space.rows,
        |index| {
            let entry = entries[index];
            let name = names::item(project, entry);
            let name = fit(&name, room);
            if entry == focus {
                let padding = " ".repeat(usize::from(room - width(&name)));
                let style = Style::new().fg(theme.focus).bg(theme.card_focus).bold();
                Line::styled(format!("{name}{padding}"), style)
            } else {
                Line::styled(name, theme.text)
            }
        },
        theme,
    );
    (names::folder(project, folder), lines)
}

/// Rows of a long list around the focused one, with how many are hidden on each end.
#[must_use]
pub fn windowed(
    count: usize,
    focus: usize,
    rows: u16,
    line: impl Fn(usize) -> Line<'static>,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let range = layout::window(count, focus, usize::from(rows));
    let (above, below) = (range.start, count - range.end);
    let mut lines: Vec<Line> = Vec::with_capacity(range.len() + 2);
    if above > 0 {
        lines.push(Line::styled(format!("↑ {above} above"), theme.dim));
    }
    lines.extend(range.map(line));
    if below > 0 {
        lines.push(Line::styled(format!("… {below} more"), theme.dim));
    }
    lines
}

/// Pieces of a line of code, each with its color.
pub(crate) fn code_spans(source: &Source, index: usize, theme: &Theme) -> Vec<Span<'static>> {
    let text = &source.lines[index];
    let mut spans = Vec::new();
    let from = source.tokens.partition_point(|token| token.line < index);
    let mut end = 0;
    for token in source.tokens[from..]
        .iter()
        .take_while(|token| token.line == index)
    {
        spans.push(Span::styled(plain(&text[end..token.start]), theme.text));
        let piece = plain(&text[token.start..token.end]);
        spans.push(Span::styled(piece, token_color(token.kind, theme)));
        end = token.end;
    }
    spans.push(Span::styled(plain(&text[end..]), theme.text));
    spans
}

/// Tabs take 4 cells; other control characters would confuse the terminal.
pub(crate) fn plain(text: &str) -> String {
    text.chars()
        .flat_map(|char| match char {
            '\t' => std::iter::repeat_n(' ', 4),
            char if char.is_control() => std::iter::repeat_n('·', 1),
            char => std::iter::repeat_n(char, 1),
        })
        .collect()
}

const fn token_color(kind: TokenKind, theme: &Theme) -> Color {
    match kind {
        TokenKind::Keyword => theme.incoming,
        TokenKind::Comment => theme.dim,
        TokenKind::String => theme.ok,
        TokenKind::Literal => theme.cycle,
        TokenKind::Type => theme.outgoing,
        TokenKind::Function => theme.focus,
    }
}
