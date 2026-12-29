//! Screen state and how it changes. No terminal, disk or processes: everything
//! here can be tested without opening a screen.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ratatui::layout::{Position, Size};
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::{FileId, LspStatus, Project, SymbolRef};
use telescope_rs_core::query::{self, Hit, Levels};
use telescope_rs_core::source::Source;

use crate::action::{Action, Direction, InReview, Walk, Window};
use crate::command::{self, Command};
use crate::panel::{Target, Toggle};
use crate::popup;
use crate::selection::{self, current_file};
use crate::state::dialogs::Pending;
use crate::state::{App, ColumnFocus, Effect, Opening, Pin, SEARCH_RESULTS, Screen, Search};
use crate::{files, keys, scroll, windows};

pub mod editor;
pub mod git;
pub mod level;
mod mouse;
pub mod navigate;
pub mod peek;
pub mod pull;
pub mod questions;
mod reader;
pub mod themes;

pub use reader::receive_declarations;

const SCANNING: &str = "scanning again…";

/// How many messages the activity panel keeps.
const LOG_LINES: usize = 6;

/// Applies a user action.
#[must_use]
pub fn update(app: App, action: Action) -> (App, Vec<Effect>) {
    let before = app.screen.clone();
    let (mut app, mut effects) = apply(app, action);
    if !matches!(action, Action::Walk(Walk::Await(_)))
        && let Some(reader) = &mut app.reader
    {
        reader.pending = Pending::default();
    }
    if app.screen != before {
        // A click says by itself what stays in sight.
        if !matches!(action, Action::Click(_)) {
            app.scroll = 0;
        }
        app.structure_scroll = 0;
    }
    effects.extend(unread(&app));
    git::ask_missing(&mut app);
    effects.extend(git::take_requests(&mut app));
    effects.extend(app.opening.take().map(Effect::Open));
    effects.append(&mut app.pending);
    (app, effects)
}

/// The file whose code is needed, if it is not the one already read.
fn unread(app: &App) -> Option<Effect> {
    let is_shown = app.reader.is_some() || windows::is_shown(app, Window::Structure);
    let path = wanted(app).filter(|_| is_shown)?;
    let is_read = app.source.as_ref().is_some_and(|(read, _)| *read == path);
    (!is_read).then_some(Effect::ReadSource(path))
}

/// The file whose code is on the screen: the one in the dialog, or the one in focus.
fn wanted(app: &App) -> Option<PathBuf> {
    match &app.reader {
        Some(reader) => Some(reader.path.clone()),
        None => selection::place_of_code(app).map(|(path, _)| path),
    }
}

/// Applies the text of a file read before, unless the focus has moved on.
#[must_use]
pub fn receive_source(app: App, path: PathBuf, source: Result<Source, String>) -> App {
    if wanted(&app).is_none_or(|current| current != path) {
        return app;
    }
    App {
        source: Some((path, source.map(Arc::new))),
        ..app
    }
}

fn apply(app: App, action: Action) -> (App, Vec<Effect>) {
    // Only the levels have something to undo besides going back.
    let action = match action {
        Action::Undo if !can_undo(&app) => Action::Back,
        action => action,
    };
    let mut app = App {
        notice: None,
        awaiting: None,
        ..app
    };
    match action {
        Action::Quit => return (app, vec![Effect::Quit]),
        Action::Rescan => {
            let app = App {
                files_read: 0,
                failure: None,
                notice: Some(SCANNING.into()),
                ..app
            };
            return (app, vec![Effect::Rescan]);
        }
        Action::Click(pointer) => return mouse::click(app, pointer),
        Action::Drag(pointer) => return (windows::drag(app, pointer), Vec::new()),
        Action::Release => {
            let mut app = app;
            app.windows.grabbed = None;
            return (app, Vec::new());
        }
        _ if app.help.is_some() => {
            let help = app.help.and_then(|page| match action {
                Action::Move(Direction::Right) | Action::CycleFolder(true) => {
                    Some(page.beside(true))
                }
                Action::Move(Direction::Left) | Action::CycleFolder(false) => {
                    Some(page.beside(false))
                }
                Action::Wheel(..) => Some(page),
                // Any other key only closes the dialog.
                _ => None,
            });
            return (App { help, ..app }, Vec::new());
        }
        Action::ToggleHelp => {
            let help = Some(keys::page_about(&app));
            return (App { help, ..app }, Vec::new());
        }
        _ if app.picker.is_some() => return themes::update(app, action),
        Action::HowToQuit => return (notify(app, ":q quits"), Vec::new()),
        _ if app.command.is_some() => return command(app, action),
        Action::OpenInEditor => return editor::open(app),
        Action::FollowEditor => return editor::ask(app),
        // The code dialog has a line of its own.
        Action::Walk(Walk::Command)
            if app.reader.is_none() || app.panel.is_some() || app.commit.is_some() =>
        {
            let command = Some(String::new());
            return (App { command, ..app }, Vec::new());
        }
        Action::ShowThemes => return (app, vec![Effect::ReadThemes]),
        Action::Wheel(pointer, is_down) => return wheel(app, pointer, is_down),
        _ if app.commit.is_some() => {
            let mut app = match app.project.clone() {
                Some(project) => git::patch::update(app, &project, action),
                None => app,
            };
            let effects = std::mem::take(&mut app.pending);
            return (app, effects);
        }
        Action::ShowHistory => return (git::show_history(app, false), Vec::new()),
        Action::ShowPeople => return (git::show_history(app, true), Vec::new()),
        Action::OpenLink => return (git::open_link(app), Vec::new()),
        Action::OpenGit => {
            let tab = app.tab;
            return (git::open_tab(app, tab), Vec::new());
        }
        // The dialog covers the windows, and the history of its file covers it.
        _ if app.reader.is_some() && app.panel.is_none() => {
            let before = app.screen.clone();
            let (app, mut effects) = reader::update(app, action);
            if app.screen != before {
                effects.extend(missing(&app));
            }
            return (app, effects);
        }
        // The chosen window may be the one with the code.
        Action::OpenReader if app.windows.is_busy() => {
            let app = reader::open(windows::update(app, Action::Back), None);
            let effects = reader::missing(&app).into_iter().collect();
            return (app, effects);
        }
        _ if app.windows.is_busy() || windows::is_about(action) => {
            return (windows::update(app, action), Vec::new());
        }
        _ => {}
    }
    let Some(project) = app.project.clone() else {
        return (app, Vec::new());
    };
    if app
        .panel
        .as_ref()
        .is_some_and(|panel| panel.review.is_some())
    {
        let (mut beside, is_done) = peek::update(app, &project, action);
        if is_done {
            let effects = git::take_requests(&mut beside);
            return (beside, effects);
        }
        app = beside;
        match action {
            Action::ToggleSeen => return questions::toggle_seen(app, &project),
            Action::Review(asked) => return in_review(app, &project, asked),
            _ => {}
        }
    }
    let before = app.screen.clone();
    let app = if app.search.is_some() {
        update_search(app, &project, action)
    } else if app.panel.is_some() {
        update_panel(app, &project, action)
    } else {
        update_screen(app, &project, action)
    };
    let mut effects = Vec::new();
    if app.screen != before {
        effects = missing(&app);
    }
    if action == Action::OpenReader {
        effects.extend(reader::missing(&app));
    }
    if action == Action::ToggleTrail {
        effects.extend(questions::saved_trail(&app, &project));
    }
    (app, effects)
}

/// Whether the keys go to a level, with nothing over it.
fn can_undo(app: &App) -> bool {
    matches!(app.screen, Screen::Level { .. })
        && app.help.is_none()
        && app.picker.is_none()
        && app.command.is_none()
        && app.commit.is_none()
        && app.reader.is_none()
        && !app.windows.is_busy()
        && can_click(app)
}

/// A key of the window of the review.
fn in_review(mut app: App, project: &Project, asked: InReview) -> (App, Vec<Effect>) {
    let Some(frame) = app.panel.as_ref().and_then(|panel| panel.review.as_deref()) else {
        return (app, Vec::new());
    };
    let at = frame.tabs.iter().position(|(part, _)| *part == frame.part);
    let tab = match asked {
        // Straight to the whole file.
        InReview::Whole => {
            let Some(mut panel) = app.panel.take() else {
                return (app, Vec::new());
            };
            let is_there = peek::enter(&app, &mut panel);
            app.panel = Some(panel);
            if !is_there {
                return (app, Vec::new());
            }
            let (app, _) = peek::update(app, project, Action::Review(InReview::Whole));
            return (app, Vec::new());
        }
        InReview::Order => {
            let app = questions::toggle_review(app, project, Toggle::Order);
            return (app, Vec::new());
        }
        InReview::Button(key) => {
            let button = frame.buttons.iter().find(|button| button.key == key);
            let Some(target) = button.map(|button| button.target.clone()) else {
                return (app, Vec::new());
            };
            let Some(panel) = app.panel.take() else {
                return (app, Vec::new());
            };
            return match target {
                Target::Act(step) => pull::step(app, step, panel),
                Target::List(list) => (git::drill(app, list, panel), Vec::new()),
                _ => (app, Vec::new()),
            };
        }
        InReview::Tab(number) => frame.tabs.get(number.saturating_sub(1)),
        InReview::Beside(forward) => {
            let count = frame.tabs.len();
            let step = if forward { 1 } else { count - 1 };
            frame.tabs.get((at.unwrap_or(0) + step) % count)
        }
    };
    let Some(&(part, _)) = tab else {
        return (app, Vec::new());
    };
    (questions::show_part(app, project, part), Vec::new())
}

/// Whether nothing covers the windows.
fn can_click(app: &App) -> bool {
    app.search.is_none() && app.panel.is_none()
}

/// Types a command on the last row, and runs it.
fn command(mut app: App, action: Action) -> (App, Vec<Effect>) {
    let Some(mut text) = app.command.take() else {
        return (app, Vec::new());
    };
    match action {
        Action::Back => return (app, Vec::new()),
        Action::Enter => {
            let is_covered = app.commit.is_some() || app.panel.is_some();
            return match command::parse(&text) {
                Some(Command::Quit) if is_covered => apply(app, Action::Back),
                Some(Command::Quit | Command::QuitAll) => (app, vec![Effect::Quit]),
                None if text.trim().is_empty() => (app, Vec::new()),
                None => (
                    notify(app, format!(":{text} is not known here")),
                    Vec::new(),
                ),
                Some(_) => (
                    notify(app, format!(":{text} works in the code: v")),
                    Vec::new(),
                ),
            };
        }
        Action::SearchInput(letter) => text.push(letter),
        Action::SearchErase if text.pop().is_none() => return (app, Vec::new()),
        _ => {}
    }
    app.command = Some(text);
    (app, Vec::new())
}

/// Rows of a step of the wheel.
const WHEEL: i32 = 3;

/// The wheel moves what is under the pointer: the structure, or whatever is behind it.
fn wheel(mut app: App, pointer: Position, is_down: bool) -> (App, Vec<Effect>) {
    let rows = if is_down { WHEEL } else { -WHEEL };
    if app.commit.is_some() {
        return (git::patch::scroll(app, rows), Vec::new());
    }
    // Over the changes beside the list of the review, they move.
    let beside = app
        .panel
        .as_ref()
        .and_then(|panel| popup::preview(app.size, panel));
    if beside.is_some_and(|area| area.contains(pointer)) {
        if let Some(mut panel) = app.panel.take() {
            if panel
                .review
                .as_ref()
                .is_some_and(|frame| frame.peek.is_none())
            {
                peek::enter(&app, &mut panel);
            }
            app.panel = Some(panel);
        }
        return apply(app, Action::Scroll(is_down));
    }
    if app.reader.is_some() && app.panel.is_none() {
        return (crate::reader::scroll(app, rows), Vec::new());
    }
    if can_click(&app) {
        if windows::is_over_structure(&app, pointer) {
            app.structure_scroll = windows::file::scrolled(&app, rows);
            return (app, Vec::new());
        }
        if let Some(app) = level::wheel(&app, pointer, is_down) {
            return (app, Vec::new());
        }
        if scroll::extent(&app).is_some() {
            return (look(app, rows), Vec::new());
        }
        if let Some(app) = mouse::to_column(&app, pointer) {
            return (app, Vec::new());
        }
    }
    let direction = if is_down {
        Direction::Down
    } else {
        Direction::Up
    };
    apply(app, Action::Move(direction))
}

/// From rows to the graph and back. The graph has no sides, so the keys go to the middle.
fn toggle_graph(mut app: App) -> App {
    app.graph = !app.graph;
    app.scroll = 0;
    app.pending.push(Effect::SaveGraph(app.graph));
    if let Screen::Level { at, .. } = &mut app.screen {
        *at = ColumnFocus::Middle;
    }
    app
}

/// Looks around the graph without moving the focus.
fn look(app: App, rows: i32) -> App {
    let Some(extent) = scroll::extent(&app) else {
        return app;
    };
    App {
        scroll: extent.moved(app.scroll, rows),
        ..app
    }
}

fn update_screen(app: App, project: &Project, action: Action) -> App {
    match action {
        Action::Move(direction) => move_focus(app, project, direction),
        Action::Enter => enter(app, project),
        Action::Back => level::leave(app),
        Action::Undo => back(app),
        Action::ShowReading
        | Action::ShowImpact
        | Action::MarkPath
        | Action::ShowCycle
        | Action::ShowDiff
        | Action::ToggleSeen
        | Action::Review(_)
        | Action::ShowCoupling
        | Action::ShowLibraries
        | Action::ShowLoose
        | Action::ToggleTrail
        | Action::ShowTrail => questions::ask(app, project, action),
        Action::OpenReader => reader::open(app, None),
        Action::Scroll(is_down) => look(app, if is_down { WHEEL } else { -WHEEL }),
        Action::Page(is_down) => {
            let page = scroll::extent(&app).map_or(0, |extent| i32::from(extent.visible) * 2 / 3);
            look(app, if is_down { page } else { -page })
        }
        Action::Edge(is_end) => look(app, if is_end { i32::MAX / 2 } else { i32::MIN / 2 }),
        Action::ToggleGraph => toggle_graph(app),
        Action::ToggleHeat => App {
            heat: !app.heat,
            ..app
        },
        Action::StartSearch => App {
            search: Some(Search::default()),
            ..app
        },
        Action::ShowImports => show(app, imports),
        Action::ShowPlace => match (current_file(&app), app.levels.clone()) {
            (Some(file), Some(levels)) => show(app, |_| level::on(levels.of(Hit::File(file)))),
            _ => app,
        },
        Action::ShowContents => show(app, contents),
        Action::ShowRelations => match app.screen {
            Screen::Contents { symbol } if app.outlines.contains_key(&symbol.file) => {
                open(app, relation_columns(symbol))
            }
            _ => notify(app, "r works on a symbol: s shows those of a file"),
        },
        Action::CycleFile(forward) => cycle(app, |file| {
            let folder = project.files[file.0 as usize].folder;
            let files = &project.folders[folder.0 as usize].files;
            step(files, |&other| other == file, forward).copied()
        }),
        Action::CycleFolder(forward) => cycle(app, |file| {
            let current = &project.folders[project.files[file.0 as usize].folder.0 as usize];
            let folders: Vec<_> = project
                .folders
                .iter()
                .filter(|folder| folder.module == current.module && !folder.files.is_empty())
                .collect();
            step(&folders, |folder| folder.id == current.id, forward)?
                .files
                .first()
                .copied()
        }),
        Action::CycleModule(forward) => cycle(app, |file| {
            let current = files::module_of(project, file);
            let firsts: Vec<_> = project
                .modules
                .iter()
                .filter_map(|module| Some((module.id, files::first_of_module(project, module.id)?)))
                .collect();
            step(&firsts, |(module, _)| *module == current, forward).map(|&(_, file)| file)
        }),
        // Handled before the screen.
        Action::OpenInEditor | Action::FollowEditor => app,
        Action::ShowHistory
        | Action::ShowPeople
        | Action::OpenGit
        | Action::OpenLink
        | Action::Compare
        | Action::ShowLineHistory
        | Action::ShowChanges
        | Action::WalkRevisions(_)
        | Action::ShowCommit
        | Action::ToggleBlame
        | Action::ToggleWindow(_)
        | Action::PushWindow(_)
        | Action::TurnWindow
        | Action::ResizeWindow(_)
        | Action::Wheel(..)
        | Action::Walk(_)
        | Action::SwitchPane
        | Action::NextSymbol(_)
        | Action::FindNext(_)
        | Action::ChooseWindow
        | Action::ResetWindows
        | Action::Click(_)
        | Action::Drag(_)
        | Action::Release
        | Action::HowToQuit
        | Action::SearchInput(_)
        | Action::SearchErase
        | Action::ShowThemes
        | Action::ToggleHelp
        | Action::Rescan
        | Action::Quit => app,
    }
}

fn update_search(mut app: App, project: &Project, action: Action) -> App {
    let Some(mut search) = app.search.take() else {
        return app;
    };
    let hits = query::search(project, &search.text, SEARCH_RESULTS);
    match action {
        Action::SearchInput(letter) => {
            search.text.push(letter);
            search.selected = 0;
        }
        Action::SearchErase => {
            search.text.pop();
            search.selected = 0;
        }
        Action::Move(direction) => {
            search.selected = walk(search.selected, hits.len(), direction);
        }
        Action::Enter => match hits.get(search.selected) {
            Some(&hit) => return level::go_to(app, hit),
            None => app.notice = Some("nothing found".into()),
        },
        Action::Back => return app,
        _ => {}
    }
    App {
        search: Some(search),
        ..app
    }
}

fn update_panel(mut app: App, project: &Project, action: Action) -> App {
    let Some(mut panel) = app.panel.take() else {
        return app;
    };
    // What is typed to narrow a list changes it at once.
    if let (Some(typed), true) = (&panel.typing, panel.narrowed.is_some()) {
        let mut typed = typed.clone();
        match action {
            Action::SearchInput(letter) => typed.push(letter),
            Action::SearchErase => {
                typed.pop();
            }
            Action::Move(direction) => panel.walk(direction),
            // What is shown stays, to be walked and opened.
            Action::Enter => {
                panel.typing = None;
                if typed.is_empty() {
                    panel.widen();
                }
            }
            Action::Back => {
                panel.typing = None;
                panel.widen();
            }
            _ => {}
        }
        if panel.typing.as_ref().is_some_and(|before| *before != typed) {
            panel.narrow(&typed);
            panel.typing = Some(typed);
        }
        app.panel = Some(panel);
        return app;
    }
    if let Some(typed) = &mut panel.typing {
        match action {
            Action::SearchInput(letter) => typed.push(letter),
            Action::SearchErase => {
                typed.pop();
            }
            Action::Enter => {
                let text = std::mem::take(typed);
                panel.typing = None;
                if panel.writing.is_some() {
                    return pull::typed(app, &text, panel);
                }
                return git::search(app, &text, panel);
            }
            // What is typed about a pull request is all there is in its dialog.
            Action::Back if panel.writing.is_some() => {
                app.panel = panel.below.map(|below| *below);
                return app;
            }
            Action::Back => panel.typing = None,
            _ => {}
        }
        app.panel = Some(panel);
        return app;
    }
    match action {
        Action::Move(direction @ (Direction::Left | Direction::Right)) => {
            if let Some(tab) = panel.tab {
                return git::open_tab(app, tab.beside(direction == Direction::Right));
            }
        }
        Action::CycleFolder(forward) if panel.tab.is_some() => {
            let tab = app.tab.beside(forward);
            return git::open_tab(app, tab);
        }
        Action::Move(direction) => panel.walk(direction),
        Action::Page(is_down) => {
            let direction = if is_down {
                Direction::Down
            } else {
                Direction::Up
            };
            for _ in 0..10 {
                panel.walk(direction);
            }
        }
        Action::Enter => match panel.target().cloned() {
            Some(Target::Place(hit)) => return level::go_to(app, hit),
            // The list stays below, for the next one.
            Some(Target::Patch(..)) if peek::enter(&app, &mut panel) => {}
            Some(Target::Patch(shown, about)) => app = git::patch::open(app, shown, about),
            Some(Target::Pull) => app = questions::show_pull(app, project),
            Some(Target::PullRequest(number)) => {
                app.opening = Some(Opening::Pull(number));
                return notify(app, format!("getting the pull request #{number}…"));
            }
            Some(Target::Nowhere) => {}
            Some(Target::Review(toggle)) => {
                app.panel = Some(panel);
                return questions::toggle_review(app, project, toggle);
            }
            Some(Target::Act(step)) => {
                let (mut app, effects) = pull::step(app, step, panel);
                app.pending.extend(effects);
                return app;
            }
            Some(Target::Home) => {
                app.opening = Some(Opening::Home);
                return app;
            }
            Some(Target::List(list)) => return git::drill(app, list, panel),
            None => {}
        },
        Action::Compare => return git::compare(app, panel),
        Action::StartSearch if panel.list.is_some() => {
            let before = panel
                .narrowed
                .as_ref()
                .map(|narrowed| narrowed.text.clone());
            let typed = before.unwrap_or_default();
            if !panel.searches_commits() {
                panel.narrow(&typed);
            }
            panel.typing = Some(typed);
        }
        Action::Back if panel.narrowed.is_some() => panel.widen(),
        Action::Back => {
            app.panel = panel.below.map(|below| *below);
            return app;
        }
        // The code dialog is below, and has the keys back when the list closes.
        _ if app.reader.is_some() => {}
        // Any other key works as if the list was not there.
        _ => return update_screen(app, project, action),
    }
    App {
        panel: Some(panel),
        ..app
    }
}

/// What the current screen needs and has not been asked for since it was opened.
fn missing(app: &App) -> Vec<Effect> {
    match app.screen {
        Screen::Contents { symbol } | Screen::RelationColumns { symbol, .. } => {
            match app.outlines.get(&symbol.file) {
                None => vec![Effect::RequestOutline(symbol.file)],
                Some(outline)
                    if outline.symbols.len() > symbol.index
                        && !app.relations.contains_key(&symbol) =>
                {
                    vec![Effect::RequestRelations(symbol)]
                }
                Some(_) => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// Applies an event from the core. See [`apply_event`].
#[must_use]
pub fn receive(app: App, event: Event) -> (App, Vec<Effect>) {
    let is_ready = matches!(event, Event::ProjectReady(_));
    let (mut app, mut effects) = apply_event(app, event);
    effects.extend(unread(&app));
    let has_diff = app.project.as_ref().is_some_and(|it| it.diff.is_some());
    let wants_review = is_ready && std::mem::take(&mut app.wants_review);
    // Whoever is already looking at something else is not interrupted.
    let is_free = app.panel.is_none() && app.search.is_none() && app.history.is_empty();
    if wants_review && has_diff && is_free {
        let (app, more) = update(app, Action::ShowDiff);
        effects.extend(more);
        return (app, effects);
    }
    // Otherwise it would look like the review failed to open. A warning says more than this.
    if wants_review && !has_diff && app.notice.is_none() {
        app = notify(app, questions::NOTHING_CHANGED);
    }
    (app, effects)
}

/// A fresh screen for another folder, keeping what is of the user and not of the project.
#[must_use]
pub fn moved(app: App, is_copy: bool) -> App {
    App {
        size: app.size,
        now: app.now,
        theme: app.theme,
        theme_name: app.theme_name,
        few_colors: app.few_colors,
        churn_days: app.churn_days,
        editor: app.editor,
        windows: app.windows,
        trails: app.trails,
        reviewed: app.reviewed,
        review: app.review,
        acted: None,
        is_copy,
        wants_review: is_copy,
        ..App::default()
    }
}

/// The terminal has another size: what fits in it changes.
#[must_use]
pub fn resized(mut app: App, size: Size) -> App {
    app.size = size;
    app
}

/// What to do in this program about a pull request that is not on the disk.
pub(crate) const CHOOSE_IT: &str = "choose it in the PRs of the git dialog (G)";

/// Shows that something extra could not be done.
fn warn(app: App, message: String) -> App {
    say(
        App {
            notice: Some(message.clone()),
            ..app
        },
        format!("✗ {message}"),
    )
}

/// On `ProjectReady` the ids change: the current
/// screen is rebuilt from the file path, and the stored symbols are discarded.
fn apply_event(app: App, event: Event) -> (App, Vec<Effect>) {
    let app = match event {
        Event::ScanProgress(files) => App {
            files_read: app.files_read.max(files),
            ..app
        },
        Event::ProjectDraft(project) => App {
            is_draft: true,
            ..show_project(app, project)
        },
        Event::ProjectReady(project) if app.is_draft => complete(app, project),
        Event::ProjectReady(project) => show_project(app, project),
        Event::Warning(message) => warn(app, message),
        Event::NotCheckedOut(message) => warn(app, format!("{message}: {CHOOSE_IT}")),
        Event::ScanFailed(message) if app.project.is_none() => App {
            failure: Some(message),
            ..app
        },
        Event::ScanFailed(message) => App {
            notice: Some(format!("the scan failed: {message}")),
            ..app
        },
        Event::Lsp { language, status } => {
            let line = match &status {
                LspStatus::Starting => "· starting the language server".into(),
                LspStatus::Indexing => "· the language server is reading".into(),
                LspStatus::Ready => "✓ language server ready".into(),
                LspStatus::Shared => "✓ using the language server of the editor".into(),
                LspStatus::Unavailable(reason) => format!("✗ {reason}"),
            };
            let is_ready = status == LspStatus::Ready;
            let mut app = say(app, line);
            app.lsp.insert(language, status);
            if !is_ready {
                return (app, Vec::new());
            }
            // What came while it was reading may be incomplete.
            app.relations.clear();
            app
        }
        Event::OutlineReady(outline) => {
            let mut app = app;
            app.lsp_failures.remove(&outline.file);
            app.outlines.insert(outline.file, outline);
            land(app)
        }
        Event::RelationsReady { symbol, relations } => {
            let mut app = app;
            app.lsp_failures.remove(&symbol.file);
            app.relations.insert(symbol, relations);
            return (app, Vec::new());
        }
        Event::LspFailed { file, message } => {
            let mut app = app;
            app.lsp_failures.insert(file, message);
            return (app, Vec::new());
        }
    };
    let effects = missing(&app);
    (app, effects)
}

/// Focuses the line the user jumped to, if its symbols are here.
fn land(app: App) -> App {
    let Some((file, line)) = app.jump else {
        return app;
    };
    let Some(outline) = app.outlines.get(&file) else {
        return app;
    };
    let found = SymbolRef {
        file,
        index: files::symbol_near(outline, line),
    };
    let screen = match app.screen {
        Screen::Contents { symbol } if symbol.file == file => Screen::Contents { symbol: found },
        Screen::RelationColumns { symbol, focus } if symbol.file == file => {
            Screen::RelationColumns {
                symbol: found,
                focus,
            }
        }
        screen => screen,
    };
    App {
        screen,
        jump: None,
        ..app
    }
}

fn move_focus(app: App, project: &Project, direction: Direction) -> App {
    if matches!(app.screen, Screen::Level { .. }) {
        return level::moved(app, direction);
    }
    let screen = navigate::moved(&app, project, direction);
    App {
        screen: screen.unwrap_or_else(|| app.screen.clone()),
        jump: None,
        ..app
    }
}

fn enter(app: App, project: &Project) -> App {
    match app.screen {
        Screen::Loading => app,
        Screen::Level { .. } => level::enter(app),
        Screen::Contents { .. } | Screen::FileColumns { .. } | Screen::RelationColumns { .. } => {
            navigate::entered(app, project)
        }
    }
}

/// Every file that imports `file` and that it imports.
pub(crate) const fn imports(file: FileId) -> Screen {
    Screen::FileColumns {
        file,
        focus: ColumnFocus::Middle,
    }
}

/// Contents of `file`, on its first symbol.
pub(crate) const fn contents(file: FileId) -> Screen {
    Screen::Contents {
        symbol: SymbolRef { file, index: 0 },
    }
}

pub(crate) const fn relation_columns(symbol: SymbolRef) -> Screen {
    Screen::RelationColumns {
        symbol,
        focus: ColumnFocus::Middle,
    }
}

/// Another view of the current file. The tabs replace each other, so that `Esc` leaves the file
/// instead of walking back through them.
fn show(app: App, view: impl Fn(FileId) -> Screen) -> App {
    let Some(file) = current_file(&app) else {
        return notify(app, "choose a file first: enter goes in, / searches");
    };
    let screen = view(file);
    let is_tab =
        |screen: &Screen| matches!(screen, Screen::FileColumns { .. } | Screen::Contents { .. });
    if std::mem::discriminant(&screen) == std::mem::discriminant(&app.screen) {
        app
    } else if is_tab(&app.screen) && (is_tab(&screen) || app.history.last() != Some(&screen)) {
        App { screen, ..app }
    } else if is_tab(&app.screen) {
        back(app)
    } else {
        open(app, screen)
    }
}

/// The same view of another file.
fn cycle(app: App, next: impl Fn(FileId) -> Option<FileId>) -> App {
    let Some(file) = current_file(&app) else {
        return notify(app, "this key goes from file to file: choose one first");
    };
    let Some(file) = next(file) else {
        return app;
    };
    let screen = match (&app.screen, &app.levels) {
        (Screen::Level { .. }, Some(levels)) => level::on(levels.of(Hit::File(file))),
        (Screen::Contents { .. } | Screen::RelationColumns { .. }, _) => contents(file),
        _ => imports(file),
    };
    App {
        screen,
        jump: None,
        ..app
    }
}

/// Item after or before the one `is_current` accepts, wrapping around.
fn step<T>(items: &[T], is_current: impl Fn(&T) -> bool, forward: bool) -> Option<&T> {
    let index = items.iter().position(is_current)?;
    let step = if forward { 1 } else { items.len() - 1 };
    items.get((index + step) % items.len())
}

/// Position after moving in a vertical list, stopping at the ends.
pub(crate) fn walk(position: usize, count: usize, direction: Direction) -> usize {
    match direction {
        Direction::Up => position.saturating_sub(1),
        Direction::Down => (position + 1).min(count.saturating_sub(1)),
        Direction::Left | Direction::Right => position,
    }
}

/// Goes to `screen`, keeping the current one to come back.
pub(crate) fn open(mut app: App, screen: Screen) -> App {
    if app.screen == screen {
        return app;
    }
    let previous = std::mem::replace(&mut app.screen, screen);
    app.history.push(previous);
    app
}

pub(crate) fn back(mut app: App) -> App {
    if let Some(screen) = app.history.pop() {
        app.screen = screen;
        app.jump = None;
    }
    app
}

pub(crate) fn notify(app: App, notice: impl Into<String>) -> App {
    App {
        notice: Some(notice.into()),
        ..app
    }
}

/// Adds a line to the activity panel.
fn say(mut app: App, line: impl Into<String>) -> App {
    app.log.push(line.into());
    let extra = app.log.len().saturating_sub(LOG_LINES);
    app.log.drain(..extra);
    app
}

/// The whole project takes the place of its draft. The ids are the same, so what the user has
/// on the screen stays.
fn complete(app: App, project: Arc<Project>) -> App {
    let levels = Arc::new(query::levels(project.clone()));
    // Where to start is better known now: go there, unless the user has already moved.
    let is_where_it_started = app.history.is_empty()
        && app.levels.as_deref().and_then(level::start) == Some(app.screen.clone());
    let screen = level::start(&levels).filter(|_| is_where_it_started);
    App {
        screen: screen.unwrap_or_else(|| app.screen.clone()),
        project: Some(project),
        levels: Some(levels),
        is_draft: false,
        ..app
    }
}

fn show_project(app: App, project: Arc<Project>) -> App {
    let levels = Arc::new(query::levels(project.clone()));
    let start = level::start(&levels);
    let old = app.project.as_deref().zip(app.levels.as_deref());
    let (screen, mut history, notice) = match old {
        None => (None, Vec::new(), app.notice),
        Some(old) => {
            let translate = |screen: &Screen| translate(old, (&project, &levels), screen);
            (
                translate(&app.screen),
                app.history.iter().filter_map(translate).collect(),
                app.notice
                    .filter(|notice| notice != SCANNING)
                    .or(Some("project updated".into())),
            )
        }
    };
    let screen = screen.or(start).unwrap_or_default();
    // Two places may have become the same one.
    while history.last() == Some(&screen) {
        history.pop();
    }
    App {
        screen,
        history,
        notice,
        project: Some(project),
        levels: Some(levels),
        failure: None,
        outlines: HashMap::new(),
        relations: HashMap::new(),
        lsp_failures: HashMap::new(),
        reader: None,
        panel: None,
        lit: None,
        mark: None,
        commit: None,
        blame: None,
        blaming: None,
        hunks: None,
        revisions: None,
        awaiting: None,
        source: None,
        jump: None,
        scroll: 0,
        structure_scroll: 0,
        ..app
    }
}

/// The same screen in a new scan, found by path. `None` if its subject is gone.
fn translate(
    (old, old_levels): (&Project, &Levels),
    (new, new_levels): (&Project, &Levels),
    screen: &Screen,
) -> Option<Screen> {
    let file = |id: FileId| query::file_at(new, &old.files[id.0 as usize].path);
    let level = |id| old_levels.same(id, new_levels);
    Some(match *screen {
        Screen::Loading => return None,
        Screen::Level { focus, pin, .. } => {
            // The focus may be gone while the level it was in stays.
            let around = || {
                let open = level(old_levels.get(focus).parent?)?;
                new_levels.busiest(open)
            };
            Screen::Level {
                focus: level(focus).or_else(around)?,
                at: ColumnFocus::Middle,
                pin: pin.and_then(|pin| {
                    Some(Pin {
                        from: level(pin.from)?,
                        ..pin
                    })
                }),
            }
        }
        Screen::FileColumns { file: id, .. } => imports(file(id)?),
        // The symbols were discarded: back to the first one of the file.
        Screen::Contents { symbol } | Screen::RelationColumns { symbol, .. } => {
            contents(file(symbol.file)?)
        }
    })
}
