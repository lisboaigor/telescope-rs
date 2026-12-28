//! Walking through the code dialog.

use ratatui::layout::Position;
use telescope_rs_core::model::{Location, SymbolRef};
use telescope_rs_core::query;

use super::{git, notify};
use crate::action::{Action, Direction, Spot, Walk};
use crate::command::{self, Base, Command};
use crate::motion::{self, Find, Motion};
use crate::reader::{
    self, area, code_area, corner, found_in, gutter, line_count, outline, panes, rolled, rows,
    settled, source, symbol_at,
};
use crate::state::dialogs::{Jump, Pending, Reader, Typing};
use crate::state::{App, Effect};
use crate::{layout, lines, selection};

/// A click: on the code or on a symbol goes to it, and out of the dialog closes it.
fn click(app: &App, mut reader: Reader, pointer: Position) -> Option<Reader> {
    if !area(app.size).contains(pointer) {
        return None;
    }
    let (symbols, code) = panes(app.size, reader.in_symbols);
    let count = line_count(app, &reader).unwrap_or(0);
    if let Some(code) = code.filter(|code| code.contains(pointer)) {
        let (first, left) = corner(app, &reader, code);
        let line = first + usize::from(pointer.y - code.y);
        if line < count {
            reader.line = line;
            reader.in_symbols = false;
            let beside = gutter(app, count, code.width).1;
            let cell = (pointer.x - code.x).checked_sub(beside);
            if let (Some(cell), Some(Ok(source))) = (cell, source(app, &reader)) {
                let text = &source.lines[line];
                let columns = 0..=motion::end(text);
                // The last one that starts at the pointer or before it.
                let column = columns
                    .rev()
                    .find(|&column| reader::cell(text, column) <= cell.saturating_add(left));
                reader.column = column.unwrap_or(0);
                reader.wanted = reader.column;
            }
        }
    } else if let Some(list) = symbols.filter(|list| list.contains(pointer))
        && let Some(outline) = outline(app, &reader)
    {
        let current = symbol_at(outline, reader.line).unwrap_or(0);
        let range = layout::window(outline.symbols.len(), current, usize::from(list.height));
        // The count of what is hidden above takes the first row.
        let row = usize::from(pointer.y - list.y).checked_sub(usize::from(range.start > 0));
        let index = row.map(|row| range.start + row);
        if let Some(index) = index.filter(|index| range.contains(index)) {
            let line = outline.symbols[index].location.line;
            reader.line = line.saturating_sub(1) as usize;
        }
    }
    Some(reader)
}

/// Opens the dialog on what is in focus, on its own line or on `at`, from 0.
#[must_use]
pub fn open(app: App, at: Option<usize>) -> App {
    let Some((path, line)) = selection::place_of_code(&app) else {
        return notify(app, "v reads a file: choose one");
    };
    let file = app
        .project
        .as_ref()
        .and_then(|project| query::file_at(project, &path));
    App {
        reader: Some(Reader {
            path,
            file,
            line: at.unwrap_or_else(|| line.map_or(0, |line| line.saturating_sub(1) as usize)),
            ..Reader::default()
        }),
        ..app
    }
}

/// The symbols of the file, if they are not here yet.
#[must_use]
pub fn missing(app: &App) -> Option<Effect> {
    missing_in(app, app.reader.as_ref()?)
}

fn missing_in(app: &App, reader: &Reader) -> Option<Effect> {
    let file = reader.file?;
    let is_known = app.outlines.contains_key(&file) || app.lsp_failures.contains_key(&file);
    (!is_known).then_some(Effect::RequestOutline(file))
}

/// Largest count: no file has more lines than this.
const MAX_COUNT: usize = 9_999_999;
/// Places kept to come back to.
const MAX_JUMPS: usize = 100;

/// Applies an action to the open dialog.
#[must_use]
pub fn update(mut app: App, action: Action) -> (App, Vec<Effect>) {
    // The one in `app` stays there meanwhile: what git says about the lines depends on it.
    let Some(mut reader) = app.reader.clone() else {
        return (app, Vec::new());
    };
    // An answer that is still on the way is for what was asked before this.
    if !matches!(action, Action::Walk(Walk::Await(_))) {
        reader.asked = None;
    }
    let mut effects = Vec::new();
    if let Action::Click(pointer) = action {
        app.reader = click(&app, reader, pointer).map(|reader| settled(&app, reader));
        return (app, effects);
    }
    if reader.typing.is_some() {
        app = typed(app, reader, action, &mut effects);
        return (app, effects);
    }

    let Pending { count, .. } = reader.pending;
    let times = count.unwrap_or(1);
    let signed = |size: usize, forward: bool| {
        let size = i64::try_from(size.saturating_mul(times)).unwrap_or(i64::MAX);
        if forward { size } else { -size }
    };
    match action {
        // While something waits, `Esc` only forgets it.
        Action::Back if reader.pending != Pending::default() => {}
        Action::Back | Action::OpenReader => {
            app.reader = None;
            return (app, effects);
        }
        Action::Move(direction @ (Direction::Up | Direction::Down)) if reader.in_symbols => {
            for _ in 0..times.min(MAX_JUMPS) {
                reader = to_symbol(&app, reader, direction == Direction::Down);
            }
        }
        Action::Move(direction) => {
            let motion = match direction {
                Direction::Up => Motion::Up,
                Direction::Down => Motion::Down,
                Direction::Left => Motion::Left,
                Direction::Right => Motion::Right,
            };
            reader = moved(&app, reader, motion, count);
        }
        Action::Edge(true) => reader = moved(&app, reader, Motion::LineEnd, None),
        Action::Edge(false) => reader = moved(&app, reader, Motion::LineStart, None),
        Action::Page(is_down) => {
            let page = usize::from(rows(app.size).saturating_sub(2)).max(1);
            reader = rolled(&app, reader, signed(page, is_down));
        }
        // Only the text: the cursor goes along when it would be left behind.
        Action::Scroll(is_down) => reader = scrolled(&app, reader, signed(1, is_down)),
        Action::NextSymbol(forward) => {
            reader = marked(reader);
            for _ in 0..times.min(MAX_JUMPS) {
                reader = to_symbol(&app, reader, forward);
            }
        }
        Action::SwitchPane => {
            if outline(&app, &reader).is_some() {
                reader.in_symbols = !reader.in_symbols;
            } else {
                app.notice = Some("the symbols of this version are not here".into());
            }
        }
        Action::StartSearch => {
            reader.typing = Some(Typing::Find);
            reader.find.clear();
            reader.is_word = false;
        }
        Action::FindNext(forward) => app = find(app, &mut reader, forward, false, times),
        Action::Enter if reader.in_symbols => reader.in_symbols = false,
        // From the line to the links of the symbol it is in.
        Action::Enter => {
            let symbol = outline(&app, &reader).map(|outline| {
                let index = symbol_at(outline, reader.line)?;
                let file = outline.file;
                Some(SymbolRef { file, index })
            });
            match symbol {
                Some(Some(symbol)) => {
                    app.reader = None;
                    let app = super::open(app, super::relation_columns(symbol));
                    return (app, effects);
                }
                Some(None) => app.notice = Some("this line comes before every symbol".into()),
                None => app.notice = Some("the symbols of this version are not here".into()),
            }
        }
        Action::ToggleBlame => app.shows_blame = !app.shows_blame,
        Action::ShowCommit
        | Action::ShowLineHistory
        | Action::ShowChanges
        | Action::WalkRevisions(_) => {
            app.reader = Some(reader);
            let app = match action {
                Action::ShowCommit => git::show_commit_of_line(app),
                Action::ShowLineHistory => git::show_line_history(app),
                Action::ShowChanges => git::show_changes(app),
                _ => git::walk_revisions(app, action == Action::WalkRevisions(true)),
            };
            return (app, effects);
        }
        Action::Walk(walk) => (app, reader) = walked(app, reader, walk, &mut effects),
        _ => {}
    }
    app.reader = Some(settled(&app, reader));
    (app, effects)
}

/// What only this dialog does.
fn walked(
    mut app: App,
    mut reader: Reader,
    walk: Walk,
    effects: &mut Vec<Effect>,
) -> (App, Reader) {
    let Pending { count, .. } = reader.pending;
    let times = count.unwrap_or(1);
    match walk {
        Walk::Await(key) => match key.to_digit(10) {
            Some(digit) => {
                let count = count.unwrap_or(0) * 10 + digit as usize;
                reader.pending.count = Some(count.min(MAX_COUNT));
            }
            None => reader.pending.prefix = Some(key),
        },
        Walk::Cancel => {}
        Walk::Go(motion) => {
            if let Motion::Letter(letter) = motion {
                reader.letter = Some(letter);
            }
            reader = moved(&app, reader, motion, count);
        }
        Walk::Again(same) => {
            if let Some(letter) = reader.letter {
                let forward = letter.forward == same;
                let motion = Motion::Letter(Find { forward, ..letter });
                reader = moved(&app, reader, motion, count);
            }
        }
        Walk::Screen(spot) => {
            let area = code_area(app.size);
            let (first, _) = corner(&app, &reader, area);
            let lines = line_count(&app, &reader).unwrap_or(0);
            let shown = usize::from(area.height)
                .min(lines - first.min(lines))
                .max(1);
            let line = match spot {
                Spot::Top => first + (times - 1).min(shown - 1),
                Spot::Middle => first + (shown - 1) / 2,
                Spot::Bottom => first + shown - times.min(shown),
            };
            // The text does not move: a line too close to the edge is not chosen.
            let margin = |is_end: bool| if is_end { 0 } else { reader::MARGIN };
            let top = first + margin(first == 0);
            let bottom = (first + shown - 1).saturating_sub(margin(first + shown >= lines));
            let line = line.max(top).min(bottom.max(top));
            reader = marked(reader);
            reader = moved(&app, reader, Motion::FirstLine, Some(line + 1));
        }
        Walk::Align(spot) => {
            if let Some(line) = count {
                reader = moved(&app, reader, Motion::FirstLine, Some(line));
            }
            let rows = usize::from(code_area(app.size).height);
            reader.top = Some(match spot {
                Spot::Top => reader.line,
                Spot::Middle => reader.line.saturating_sub(rows / 2),
                Spot::Bottom => (reader.line + 1).saturating_sub(rows),
            });
        }
        Walk::HalfPage(is_down) => {
            let half = usize::from(rows(app.size) / 2).max(1);
            let lines = i64::try_from(count.unwrap_or(half)).unwrap_or(i64::MAX);
            reader = rolled(&app, reader, if is_down { lines } else { -lines });
        }
        Walk::Word(forward) => match word(&app, &reader) {
            Some((start, name)) => {
                reader.find = name;
                reader.is_word = true;
                // Marked where the cursor is, and looked for from the beginning of the word.
                reader = marked(reader);
                reader.column = start;
                app = find(app, &mut reader, forward, false, times);
            }
            None => app.notice = Some("there is no word here".into()),
        },
        Walk::Declaration => (app, reader) = declaration(app, reader, effects),
        Walk::Change(forward) => {
            let starts = lines::hunks(&app).iter();
            let mut starts: Vec<_> = starts
                .map(|hunk| hunk.after.0.saturating_sub(1) as usize)
                .filter(|&line| {
                    if forward {
                        line > reader.line
                    } else {
                        line < reader.line
                    }
                })
                .collect();
            if !forward {
                starts.reverse();
            }
            match starts.get(times - 1).or(starts.last()) {
                Some(&line) => {
                    reader = marked(reader);
                    reader = moved(&app, reader, Motion::FirstLine, Some(line + 1));
                }
                None => app.notice = Some("no more changes that are not committed".into()),
            }
        }
        // In the list of symbols, the way back to the code.
        Walk::Jump(_) if reader.in_symbols => reader.in_symbols = false,
        Walk::Jump(forward) => (app, reader) = jumped(app, reader, forward, times, effects),
        Walk::Command => {
            // As in Neovim, a count becomes that many lines from here.
            let lines = count.map_or_else(String::new, |count| format!(".+{}", count - 1));
            reader.typing = Some(Typing::Command(lines));
        }
    }
    (app, reader)
}

/// The dialog after a motion. One that leads nowhere changes nothing.
fn moved(app: &App, reader: Reader, motion: Motion, count: Option<usize>) -> Reader {
    let lines = match source(app, &reader) {
        Some(Ok(source)) => &source.lines[..],
        _ => &[],
    };
    let Some((line, column)) = motion::go(lines, (reader.line, reader.column), motion, count)
    else {
        return reader;
    };
    let end = motion::end(&lines[line]);
    let reader = if motion.is_jump() && line != reader.line {
        marked(reader)
    } else {
        reader
    };
    let (column, wanted) = match motion {
        _ if motion.keeps_column() => (reader.wanted.min(end), reader.wanted),
        // It stays at the end of the lines it goes through.
        Motion::LineEnd => (end, usize::MAX),
        _ => (column.min(end), column),
    };
    Reader {
        line,
        column,
        wanted,
        ..reader
    }
}

/// The text `lines` lines down, or up, and the cursor only if it would be out of sight.
fn scrolled(app: &App, reader: Reader, lines: i64) -> Reader {
    let area = code_area(app.size);
    let (top, _) = corner(app, &reader, area);
    let count = line_count(app, &reader).unwrap_or(0);
    let rows = usize::from(area.height);
    let last_top = count.saturating_sub(rows);
    let top = i64::try_from(top).unwrap_or(i64::MAX).saturating_add(lines);
    let top = usize::try_from(top).unwrap_or(0).min(last_top);
    let margin = reader::MARGIN.min(rows.saturating_sub(1) / 2);
    let first = if top == 0 { 0 } else { top + margin };
    let last = if top == last_top {
        count.saturating_sub(1)
    } else {
        (top + rows).saturating_sub(margin + 1)
    };
    let line = reader.line.max(first).min(last.max(first));
    let column = reader.wanted;
    Reader {
        line,
        column: if line == reader.line {
            reader.column
        } else {
            column
        },
        top: Some(top),
        ..reader
    }
}

/// Keeps where the cursor is, to come back to it. What was ahead is forgotten.
fn marked(mut reader: Reader) -> Reader {
    let here = Jump {
        path: reader.path.clone(),
        line: reader.line,
        column: reader.column,
    };
    // Each line is there only once, as in Neovim.
    reader
        .jumps
        .retain(|jump| (&jump.path, jump.line) != (&here.path, here.line));
    reader.jumps.push(here);
    let extra = reader.jumps.len().saturating_sub(MAX_JUMPS);
    reader.jumps.drain(..extra);
    reader.jump = reader.jumps.len();
    reader
}

/// Back to the place before a jump, or forward again.
fn jumped(
    app: App,
    mut reader: Reader,
    forward: bool,
    times: usize,
    effects: &mut Vec<Effect>,
) -> (App, Reader) {
    let is_new = reader.jump >= reader.jumps.len();
    let next = if forward {
        Some(reader.jump.saturating_add(times)).filter(|&next| next < reader.jumps.len())
    } else {
        reader.jump.checked_sub(times)
    };
    let Some(next) = next else {
        // For a terminal this key is `Tab`, which is expected to go to what is beside the code.
        if forward && outline(&app, &reader).is_some() {
            reader.in_symbols = true;
            return (app, reader);
        }
        let text = if forward {
            "no jump to go forward to, and no symbols here"
        } else {
            "no jump to go back from"
        };
        return (notify(app, text), reader);
    };
    let target = reader.jumps[next].clone();
    if is_new {
        // To be able to come here again.
        reader = marked(reader);
    }
    let found = reader.jumps.iter().position(|jump| *jump == target);
    reader.jump = found.unwrap_or(next);
    let reader = visit(&app, reader, target, effects);
    (app, reader)
}

/// The dialog on a place, in this file or in another one.
fn visit(app: &App, reader: Reader, to: Jump, effects: &mut Vec<Effect>) -> Reader {
    let reader = Reader {
        line: to.line,
        column: to.column,
        wanted: to.column,
        ..reader
    };
    if to.path == reader.path {
        return reader;
    }
    let project = app.project.as_ref();
    let file = project.and_then(|project| query::file_at(project, &to.path));
    let reader = Reader {
        path: to.path,
        file,
        top: None,
        left: 0,
        in_symbols: false,
        past: None,
        ..reader
    };
    effects.extend(missing_in(app, &reader));
    reader
}

/// The word under the cursor.
fn word(app: &App, reader: &Reader) -> Option<(usize, String)> {
    let source = source(app, reader)?.ok()?;
    motion::word_at(source.lines.get(reader.line)?, reader.column)
}

/// Goes to where the word under the cursor is declared: in this file or, if it is not, in the
/// ones it imports, which are read first.
fn declaration(app: App, mut reader: Reader, effects: &mut Vec<Effect>) -> (App, Reader) {
    let Some((_, name)) = word(&app, &reader) else {
        return (notify(app, "there is no word here"), reader);
    };
    let Some(Ok(source)) = source(&app, &reader) else {
        return (app, reader);
    };
    let here = source.outline.iter().find(|other| other.name == name);
    if let Some(declaration) = here {
        let line = declaration.line.saturating_sub(1) as usize;
        if line == reader.line {
            return (notify(app, format!("{name} is declared here")), reader);
        }
        let text = source.lines.get(line).map_or("", String::as_str);
        let start = text.find(&name).unwrap_or(0);
        let to = Jump {
            path: reader.path.clone(),
            line,
            column: text[..start].chars().count(),
        };
        reader = visit(&app, marked(reader), to, effects);
        return (app, reader);
    }
    let imports = reader
        .file
        .zip(app.project.as_ref())
        .map(|(file, project)| {
            let imports = query::neighbors(project, file).imports.iter();
            let paths =
                imports.map(|other| project.root.join(&project.files[other.0 as usize].path));
            paths.collect::<Vec<_>>()
        });
    let paths = imports.unwrap_or_default();
    if paths.is_empty() {
        return (notify(app, not_declared(&name)), reader);
    }
    reader.asked = Some(name.clone());
    effects.push(Effect::FindDeclaration { name, paths });
    (app, reader)
}

fn not_declared(name: &str) -> String {
    format!("{name} is declared neither here nor in what this file imports")
}

/// Goes to the declaration that was asked for, unless the user did something else meanwhile.
#[must_use]
pub fn receive_declarations(mut app: App, name: &str, found: &[Location]) -> (App, Vec<Effect>) {
    let mut effects = Vec::new();
    let is_asked = |reader: &Reader| reader.asked.as_deref() == Some(name);
    let Some(mut reader) = app.reader.clone().filter(is_asked) else {
        return (app, effects);
    };
    reader.asked = None;
    match found {
        [] => app.notice = Some(not_declared(name)),
        [first, others @ ..] => {
            let to = Jump {
                path: first.path.clone(),
                line: first.line.saturating_sub(1) as usize,
                column: first.column.saturating_sub(1) as usize,
            };
            reader = visit(&app, marked(reader), to, &mut effects);
            if !others.is_empty() {
                let count = found.len();
                app.notice = Some(format!("{name} is declared in {count} places: the first"));
            }
        }
    }
    app.reader = Some(settled(&app, reader));
    effects.extend(super::unread(&app));
    (app, effects)
}

/// A key while a text or a command is being typed.
fn typed(mut app: App, mut reader: Reader, action: Action, effects: &mut Vec<Effect>) -> App {
    let Some(typing) = reader.typing.take() else {
        return app;
    };
    match (action, typing) {
        (Action::SearchInput(letter), Typing::Find) => {
            reader.find.push(letter);
            reader.typing = Some(Typing::Find);
        }
        (Action::SearchInput(letter), Typing::Command(mut text)) => {
            text.push(letter);
            reader.typing = Some(Typing::Command(text));
        }
        // Erasing past the beginning gives up.
        (Action::SearchErase, Typing::Find) => {
            reader.typing = reader.find.pop().map(|_| Typing::Find);
        }
        (Action::SearchErase, Typing::Command(mut text)) => {
            reader.typing = text.pop().map(|_| Typing::Command(text));
        }
        (Action::Enter, Typing::Find) => {
            if !reader.find.is_empty() {
                app = find(app, &mut reader, true, true, 1);
            }
        }
        (Action::Enter, Typing::Command(text)) => {
            return match command::parse(&text) {
                Some(command) => ran(app, reader, command, effects),
                None => {
                    let notice = format!("“:{text}” is not a command to go somewhere");
                    app.notice = (!text.is_empty()).then_some(notice);
                    app.reader = Some(reader);
                    app
                }
            };
        }
        (Action::Back, Typing::Find) => reader.find.clear(),
        (Action::Back, Typing::Command(_)) => {}
        (_, typing) => reader.typing = Some(typing),
    }
    app.reader = Some(settled(&app, reader));
    app
}

/// Runs a command.
fn ran(mut app: App, mut reader: Reader, command: Command, effects: &mut Vec<Effect>) -> App {
    match command {
        Command::Quit => {
            app.reader = None;
            return app;
        }
        Command::QuitAll => effects.push(Effect::Quit),
        Command::Unmark => reader.find.clear(),
        Command::Line(base, by) => {
            let count = line_count(&app, &reader).unwrap_or(0);
            let base = match base {
                Base::Start => 0,
                Base::Cursor => reader.line + 1,
                Base::End => count,
            };
            let line = i64::try_from(base).unwrap_or(i64::MAX).saturating_add(by);
            let line = usize::try_from(line).unwrap_or(0).max(1);
            reader = moved(&app, reader, Motion::FirstLine, Some(line));
            // A command goes to the text of the line, not to the column.
            reader = moved(&app, reader, Motion::FirstText, None);
        }
        Command::Find(text, forward) => {
            // Without a text, the one from before.
            if !text.is_empty() {
                reader.find = text;
                reader.is_word = false;
            }
            app = find(app, &mut reader, forward, false, 1);
        }
        Command::Open(text) => match file_named(&app, &text) {
            Ok(path) => {
                let to = Jump {
                    path,
                    line: 0,
                    column: 0,
                };
                if to.path != reader.path {
                    reader = visit(&app, marked(reader), to, effects);
                }
            }
            Err(notice) => app.notice = Some(notice),
        },
    }
    app.reader = Some(settled(&app, reader));
    app
}

/// The file with this path or, if there is none, the only one whose path ends like this.
fn file_named(app: &App, text: &str) -> Result<std::path::PathBuf, String> {
    let project = app.project.as_ref();
    let project = project.ok_or("the project is not here yet")?;
    if let Some(file) = query::file_at(project, text.as_ref()) {
        return Ok(project.root.join(&project.files[file.0 as usize].path));
    }
    let mut found = project
        .files
        .iter()
        .filter(|file| file.path.ends_with(text));
    match (found.next(), found.count()) {
        (None, _) => Err(format!("no file is “{text}”")),
        (Some(file), 0) => Ok(project.root.join(&file.path)),
        (Some(_), others) => Err(format!(
            "{} files are “{text}”: say more of the path",
            others + 1
        )),
    }
}

/// The dialog on the closest symbol after or before the focused line.
fn to_symbol(app: &App, reader: Reader, forward: bool) -> Reader {
    let lines = outline(app, &reader).into_iter().flat_map(|outline| {
        let symbols = outline.symbols.iter();
        symbols.map(|symbol| symbol.location.line.saturating_sub(1) as usize)
    });
    let next = if forward {
        lines.filter(|&line| line > reader.line).min()
    } else {
        lines.filter(|&line| line < reader.line).max()
    };
    match next {
        Some(line) => Reader {
            line,
            column: 0,
            wanted: 0,
            ..reader
        },
        None => reader,
    }
}

/// Goes to the next place with the text, wrapping around. `here` accepts the one under the
/// cursor.
fn find(app: App, reader: &mut Reader, forward: bool, here: bool, times: usize) -> App {
    if reader.find.is_empty() {
        return notify(app, "nothing to find yet: / starts");
    }
    let lines = match source(&app, reader) {
        Some(Ok(source)) => &source.lines[..],
        _ => &[],
    };
    let places = lines.iter().enumerate().flat_map(|(line, text)| {
        let found = found_in(text, reader);
        found.map(move |(start, _)| (line, text[..start].chars().count()))
    });
    let places: Vec<_> = places.collect();
    let cursor = (reader.line, reader.column);
    let count = places.len();
    if count == 0 {
        let notice = format!("“{}” is not in this file", reader.find);
        return notify(app, notice);
    }
    let steps = (times - 1) % count;
    let index = if forward {
        let next = places.partition_point(|&place| place < cursor || (!here && place == cursor));
        (next + steps) % count
    } else {
        let before = places.partition_point(|&place| place < cursor);
        (before + 2 * count - 1 - steps) % count
    };
    if places[index] != cursor {
        *reader = marked(std::mem::take(reader));
    }
    (reader.line, reader.column) = places[index];
    reader.wanted = reader.column;
    app
}
