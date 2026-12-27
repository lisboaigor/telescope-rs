//! The window about what is in focus: what is inside a folder, the structure of a file or, on the screens that already show
//! the symbols, the code of the one in focus.

use std::collections::HashMap;

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use telescope_rs_core::model::{FolderId, Language, Project, SymbolKind};
use telescope_rs_core::query::{self, Part};
use telescope_rs_core::source::{Declaration, Source};

use super::content::{Space, code_spans};
use crate::canvas::{fit, width};
use crate::files::last_line;
use crate::names;
use crate::selection;
use crate::state::{App, Screen};
use crate::theme::Theme;

/// A row of the structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// Name of a group and how many there are in it.
    Group(&'static str, usize),
    /// A declaration, by its position in the outline.
    Declared {
        /// Position in [`Source::outline`].
        index: usize,
        /// 0 for what is at the top of the file.
        depth: usize,
    },
    /// Between two groups.
    Empty,
}

/// Groups, in the order they are shown.
const GROUPS: [&str; 4] = ["Types", "Functions", "Constants", "Modules"];

const fn group_of(kind: SymbolKind) -> usize {
    match kind {
        SymbolKind::Function | SymbolKind::Method => 1,
        SymbolKind::Constant => 2,
        SymbolKind::Module => 3,
        _ => 0,
    }
}

/// The declarations in groups. In Rust, what is in the blocks of a type goes below it: the
/// methods of `impl X` directly, and those of a trait below the name of the trait.
#[must_use]
pub fn structure(outline: &[Declaration]) -> Vec<Row> {
    let types: HashMap<&str, usize> = outline
        .iter()
        .enumerate()
        .filter(|(_, declared)| declared.depth == 0 && declared.kind != SymbolKind::Impl)
        .filter(|(_, declared)| group_of(declared.kind) == 0)
        .map(|(index, declared)| (declared.name.as_str(), index))
        .collect();
    let mut groups: [Vec<usize>; 4] = Default::default();
    // Rows below each declaration at the top.
    let mut below: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    // Where what comes next goes, and how much deeper.
    let (mut owner, mut deeper) = (0, 0);
    for (index, declared) in outline.iter().enumerate() {
        if declared.depth > 0 {
            let row = (index, declared.depth + deeper);
            below.entry(owner).or_default().push(row);
            continue;
        }
        (owner, deeper) = (index, 0);
        if declared.kind == SymbolKind::Impl {
            let (of_trait, target) = query::impl_parts(&declared.name);
            if let Some(&target) = types.get(target) {
                owner = target;
                if of_trait.is_some() {
                    deeper = 1;
                    below.entry(owner).or_default().push((index, 1));
                }
                continue;
            }
        }
        groups[group_of(declared.kind)].push(index);
    }

    let mut rows = Vec::new();
    for (title, heads) in GROUPS.into_iter().zip(groups) {
        if heads.is_empty() {
            continue;
        }
        if !rows.is_empty() {
            rows.push(Row::Empty);
        }
        rows.push(Row::Group(title, heads.len()));
        for index in heads {
            rows.push(Row::Declared { index, depth: 0 });
            let inner = below.remove(&index).unwrap_or_default();
            let inner = inner.into_iter();
            rows.extend(inner.map(|(index, depth)| Row::Declared { index, depth }));
        }
    }
    rows
}

/// A row of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderRow {
    /// Name of a group and how many there are in it.
    Group(&'static str, usize),
    /// A subfolder or a file, and how deep it is.
    Part(Part, usize),
    /// Between two groups.
    Empty,
}

/// All the subfolders, each one below the one it is in, and the files directly inside.
#[must_use]
pub fn folder_rows(project: &Project, folder: FolderId) -> Vec<FolderRow> {
    let data = &project.folders[folder.0 as usize];
    let mut rows = Vec::new();
    if !data.folders.is_empty() {
        rows.push(FolderRow::Group("Folders", data.folders.len()));
        let mut pending: Vec<_> = data.folders.iter().rev().map(|&inner| (inner, 0)).collect();
        while let Some((inner, depth)) = pending.pop() {
            rows.push(FolderRow::Part(Part::Folder(inner), depth));
            let below = project.folders[inner.0 as usize].folders.iter().rev();
            pending.extend(below.map(|&below| (below, depth + 1)));
        }
    }
    if !data.files.is_empty() {
        if !rows.is_empty() {
            rows.push(FolderRow::Empty);
        }
        rows.push(FolderRow::Group("Files", data.files.len()));
        let files = data.files.iter().copied();
        rows.extend(files.map(|file| FolderRow::Part(Part::File(file), 0)));
    }
    rows
}

fn folder_line(project: &Project, row: &FolderRow, room: u16, theme: &Theme) -> Line<'static> {
    let (part, depth) = match *row {
        FolderRow::Empty => return Line::default(),
        FolderRow::Group(title, count) => return group_line(title, count, room, theme),
        FolderRow::Part(part, depth) => (part, depth),
    };
    let (name, detail, color) = match part {
        Part::Folder(folder) => {
            let files = query::files_under(project, folder).len();
            (
                names::folder(project, folder),
                names::count(files, "file"),
                theme.outgoing,
            )
        }
        Part::File(file) => {
            let neighbors = query::neighbors(project, file);
            let (importers, imports) = (neighbors.importers.len(), neighbors.imports.len());
            let detail = format!("▲ {importers:<2} ▼ {imports:<2}");
            (names::file(project, file), detail, theme.text)
        }
    };
    let indent = "  ".repeat(depth);
    let left = room.saturating_sub(width(&detail) + 1);
    let name = fit(&format!("{indent}{name}"), left);
    let padding = usize::from(left - width(&name)) + 1;
    Line::from(vec![
        Span::styled(name, color),
        Span::styled(format!("{}{detail}", " ".repeat(padding)), theme.dim),
    ])
}

/// What the window has to show.
enum View<'a> {
    Folder(FolderId, Vec<FolderRow>),
    Structure(&'a [Declaration], Vec<Row>),
    /// The code, with the lines of the symbol in focus, from 0: where the comments above it
    /// start, its own and its last one.
    Code(&'a Source, [usize; 3]),
}

/// Whether the screen already has the structure, so that the window has the code.
#[must_use]
pub const fn shows_code(app: &App) -> bool {
    matches!(
        app.screen,
        Screen::Contents { .. } | Screen::RelationColumns { .. }
    )
}

/// `None` before the file is read.
fn view(app: &App) -> Option<View<'_>> {
    if let Some(folder) = selection::folder(app) {
        let project = app.project.as_ref()?;
        return Some(View::Folder(folder, folder_rows(project, folder)));
    }
    let (path, line) = selection::place_of_code(app)?;
    let source = match &app.source {
        Some((read, Ok(source))) if *read == path => source,
        _ => return None,
    };
    Some(match line.filter(|_| shows_code(app)) {
        Some(line) if !source.lines.is_empty() => {
            let line = (line.saturating_sub(1) as usize).min(source.lines.len() - 1);
            View::Code(
                source,
                [first_of(source, line), line, last_line(source, line)],
            )
        }
        _ => View::Structure(&source.outline, structure(&source.outline)),
    })
}

/// Line where the comments and attributes right above `line` start.
fn first_of(source: &Source, line: usize) -> usize {
    let is_attached = |text: &str| {
        let text = text.trim_start();
        ["//", "/*", "*", "#[", "@"]
            .iter()
            .any(|start| text.starts_with(start))
    };
    let above = source.lines[..line].iter().rev();
    line - above.take_while(|text| is_attached(text)).count()
}

/// Title and rows. `None` if the focus is on no file.
#[must_use]
pub fn lines(app: &App, project: &Project, space: Space) -> Option<(String, Vec<Line<'static>>)> {
    let theme = &app.theme;
    if let Some(View::Folder(folder, all)) = view(app) {
        let first = first_row(app, space.rows).unwrap_or(0);
        let shown = all.iter().skip(first).take(usize::from(space.rows));
        let lines = shown.map(|row| folder_line(project, row, space.width, theme));
        let title = format!("Structure · {}", names::folder(project, folder));
        return Some((title, lines.collect()));
    }
    let (path, _) = selection::place_of_code(app)?;
    let shown = path.strip_prefix(&project.root).unwrap_or(&path);
    let name = shown.file_name().unwrap_or(shown.as_os_str());
    let name = name.to_string_lossy();
    let rows = usize::from(space.rows);
    let first = first_row(app, space.rows).unwrap_or(0);
    let message = |text: &str, color| vec![Line::styled(fit(text, space.width), color)];

    Some(match view(app) {
        // Folders were left above.
        None | Some(View::Folder(..)) => {
            let error = match &app.source {
                Some((read, Err(error))) if *read == path => Some(error),
                _ => None,
            };
            let lines = match error {
                Some(error) => message(error, theme.cycle),
                None => message("reading…", theme.dim),
            };
            (format!("Structure · {name}"), lines)
        }
        Some(View::Structure([], _)) => (
            format!("Structure · {name}"),
            message("nothing declared here", theme.dim),
        ),
        Some(View::Structure(outline, all)) => {
            let language = project.languages.of(&path).unwrap_or(Language::Unknown);
            let lines = all
                .iter()
                .skip(first)
                .take(rows)
                .map(|row| structure_line(row, outline, language, space.width, theme))
                .collect();
            (format!("Structure · {name}"), lines)
        }
        Some(View::Code(source, [from, _, to])) => {
            let last = (first + rows).min(source.lines.len());
            let digits = last.to_string().len();
            let lines = (first..last)
                .map(|index| code_line(source, index, digits, (from..=to).contains(&index), theme))
                .collect();
            (format!("Code · {name}"), lines)
        }
    })
}

/// Letter and color of a kind. The group already says it; the letter tells them apart
/// within it.
const fn mark(kind: SymbolKind, language: Language, theme: &Theme) -> (&'static str, Color) {
    match kind {
        SymbolKind::Struct => ("S", theme.outgoing),
        SymbolKind::Class => ("C", theme.outgoing),
        SymbolKind::Enum => ("E", theme.outgoing),
        SymbolKind::Interface => match language {
            Language::Rust => ("T", theme.ok),
            _ => ("I", theme.ok),
        },
        SymbolKind::TypeAlias => ("=", theme.ok),
        SymbolKind::Impl => ("+", theme.ok),
        SymbolKind::Function | SymbolKind::Method => ("ƒ", theme.incoming),
        SymbolKind::Constant => ("#", theme.focus),
        SymbolKind::Module => ("▪", theme.dim),
        _ => ("·", theme.dim),
    }
}

/// Name of a group, a rule and how many there are in it.
fn group_line(title: &'static str, count: usize, room: u16, theme: &Theme) -> Line<'static> {
    let count = count.to_string();
    let rule = room.saturating_sub(width(title) + width(&count) + 2);
    let rule = format!(" {} ", "─".repeat(usize::from(rule)));
    Line::from(vec![
        Span::styled(title, Style::new().fg(theme.focus).bold()),
        Span::styled(rule, Style::new().fg(theme.faint)),
        Span::styled(count, theme.dim),
    ])
}

fn structure_line(
    row: &Row,
    outline: &[Declaration],
    language: Language,
    room: u16,
    theme: &Theme,
) -> Line<'static> {
    let (index, depth) = match *row {
        Row::Empty => return Line::default(),
        Row::Group(title, count) => return group_line(title, count, room, theme),
        Row::Declared { index, depth } => (index, depth),
    };
    let declared = &outline[index];
    let (letter, own) = mark(declared.kind, language, theme);
    let name = match (declared.kind, query::impl_parts(&declared.name)) {
        // Below its type, only the trait is news.
        (SymbolKind::Impl, (Some(of_trait), _)) if depth > 0 => of_trait.to_owned(),
        _ => names::symbol(&declared.name, declared.kind),
    };
    let number = declared.line.to_string();
    let head = format!("{}{letter} ", "  ".repeat(depth));
    let left = room.saturating_sub(width(&head) + width(&number) + 1);
    let name = fit(&name, left);
    let padding = usize::from(left - width(&name)) + 1;
    // What the others can use stands out.
    let color = if declared.is_public {
        theme.text
    } else {
        theme.dim
    };
    let style = Style::new().fg(color);
    let style = if depth == 0 && declared.is_public {
        style.bold()
    } else {
        style
    };
    Line::from(vec![
        Span::styled(head, own),
        Span::styled(name, style),
        Span::styled(format!("{}{number}", " ".repeat(padding)), theme.dim),
    ])
}

/// Number and code of a line. The number is lit on the lines of the symbol in focus.
fn code_line(
    source: &Source,
    index: usize,
    digits: usize,
    is_focused: bool,
    theme: &Theme,
) -> Line<'static> {
    let (bar, color) = if is_focused {
        ("▎", theme.focus)
    } else {
        (" ", theme.faint)
    };
    let mut spans = vec![Span::styled(
        format!("{:>digits$}{bar}", index + 1),
        Style::new().fg(color),
    )];
    spans.extend(code_spans(source, index, theme));
    Line::from(spans)
}

/// Where the window starts by itself, and the farthest it may start.
fn range(app: &App, rows: u16) -> Option<(usize, usize)> {
    let rows = usize::from(rows);
    Some(match view(app)? {
        View::Folder(_, all) => (0, all.len().saturating_sub(rows)),
        View::Structure(_, all) => (0, all.len().saturating_sub(rows)),
        View::Code(source, [from, line, _]) => {
            let last = source.lines.len().saturating_sub(rows);
            // Long comments would leave no room for the code: they are above, a scroll away.
            let start = if line - from <= rows / 4 { from } else { line };
            (start.min(last), last)
        }
    })
}

/// First row shown, from 0, with `rows` rows. `None` before the file is read.
#[must_use]
pub fn first_row(app: &App, rows: u16) -> Option<usize> {
    let (own, last) = range(app, rows)?;
    let first = i64::from(app.structure_scroll) + own as i64;
    Some(usize::try_from(first).unwrap_or(0).min(last))
}

/// Line of the code, from 0, that a row of the window leads to.
#[must_use]
pub fn line_at(app: &App, row: usize) -> Option<usize> {
    match view(app)? {
        View::Folder(..) => None,
        View::Code(..) => Some(row),
        View::Structure(outline, all) => {
            // A heading leads to the first of its group.
            let below = all.iter().skip(row);
            let index = below.clone().find_map(|row| match row {
                Row::Declared { index, .. } => Some(*index),
                _ => None,
            });
            let line = index.map_or(1, |index| outline[index].line);
            Some(line.saturating_sub(1) as usize)
        }
    }
}

/// Subfolder or file that a row of the window leads to, when it shows a folder.
#[must_use]
pub fn part_at(app: &App, row: usize) -> Option<Part> {
    match view(app)? {
        View::Folder(_, all) => match all.get(row)? {
            FolderRow::Part(part, _) => Some(*part),
            FolderRow::Group(..) | FolderRow::Empty => None,
        },
        View::Structure(..) | View::Code(..) => None,
    }
}

/// [`App::structure_scroll`] after `moved` more rows, without going past the ends.
#[must_use]
pub fn scrolled(app: &App, moved: i32) -> i32 {
    let Some((own, last)) = range(app, super::structure_rows(app)) else {
        return 0;
    };
    let limit = |rows: usize| i32::try_from(rows).unwrap_or(i32::MAX);
    app.structure_scroll
        .saturating_add(moved)
        .clamp(-limit(own), limit(last - own))
}

#[cfg(test)]
mod tests {
    use telescope_rs_core::model::Languages;
    use telescope_rs_core::source;

    use super::*;

    #[test]
    fn blocks_go_below_their_type() {
        let text = "mod a; const M: u8 = 1; fn run() {} pub struct Cart;
            impl Cart { fn add() {} } impl Price for Cart { fn price() {} }
            impl Show for other::Label { fn show() {} }";
        let outline = source::analyze(&Languages::default(), Some(Language::Rust), text).outline;
        let rows: Vec<String> = structure(&outline)
            .iter()
            .map(|row| match row {
                Row::Group(title, count) => format!("{title} {count}"),
                Row::Declared { index, depth } => {
                    format!("{}{}", ">".repeat(*depth), outline[*index].name)
                }
                Row::Empty => String::new(),
            })
            .collect();
        assert_eq!(
            rows,
            [
                "Types 2",
                "Cart",
                ">add",
                ">impl Price for Cart",
                ">>price",
                "impl Show for other::Label",
                ">show",
                "",
                "Functions 1",
                "run",
                "",
                "Constants 1",
                "M",
                "",
                "Modules 1",
                "a",
            ]
        );
    }
}
