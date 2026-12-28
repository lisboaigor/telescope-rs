//! Everything that comes from git: who changed what, the history, the branches and what is
//! not committed. Here is what to ask and what to do with the answers; see [`crate::ask`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use telescope_rs_core::git::{self, Filter, Page, Search};
use telescope_rs_core::model::Project;
use telescope_rs_core::query::Hit;

use super::notify;
use crate::ask::{Answer, List, Reply, Request, Shown, Tab, Version, about};
use crate::lines::{blame, commit_of_line, hunks, lines_in_focus, version};
use crate::panel::{Panel, Target};
use crate::state::dialogs::Past;
use crate::state::{App, Effect};
use crate::{lists, selection};

pub mod patch;

/// Opens the git dialog on a view. The list comes later.
pub(super) fn open_tab(mut app: App, tab: Tab) -> App {
    app.tab = tab;
    // Reading the weeks is heavy: only when asked, not on the way to another tab.
    if tab == Tab::Trend {
        app.awaiting = None;
        app.panel = Some(Panel {
            tab: Some(tab),
            ..lists::trend_start()
        });
        return app;
    }
    app.panel = Some(Panel {
        tab: Some(tab),
        ..Panel::new("Git", "asking git…", Vec::new())
    });
    wait_for(app, tab.list(), None)
}

/// Asks for a list. `below` is the one that `Esc` goes back to.
fn wait_for(mut app: App, list: List, below: Option<Panel>) -> App {
    app.asking.push(Request::List(list.clone()));
    app.awaiting = Some((list, below.map(Box::new)));
    app
}

/// Opens the list a row leads to, over the one it is in.
pub(super) fn drill(app: App, list: List, below: Panel) -> App {
    let mut app = notify(app, "asking git…");
    app.panel = Some(below.clone());
    wait_for(app, list, Some(below))
}

/// Path the commands are about: of the open list, of the file in the code dialog or of what is
/// in focus.
fn subject(app: &App, project: &Project) -> Option<PathBuf> {
    if let Some(version) = version(app).filter(|_| app.reader.is_some()) {
        return Some(version.path);
    }
    Some(match selection::focused(app, project)? {
        Hit::Module(module) => {
            let root = project.modules[module.0 as usize].root;
            project.folders[root.0 as usize].path.clone()
        }
        Hit::Folder(folder) => project.folders[folder.0 as usize].path.clone(),
        Hit::File(file) => project.files[file.0 as usize].path.clone(),
    })
}

/// Lists the commits, or the people, of what is in focus. From one of these lists to the other
/// the subject stays; the same key again widens it to the whole project, and back.
pub(super) fn show_history(app: App, of_people: bool) -> App {
    let Some(project) = app.project.clone() else {
        return app;
    };
    let own = subject(&app, &project);
    let open = app.panel.as_ref().and_then(|panel| panel.list.as_ref());
    let path = match open {
        Some(List::People(path)) if of_people => widened(path, own),
        Some(List::Commits(filter)) if !of_people && *filter == about(filter.path.clone()) => {
            widened(&filter.path, own)
        }
        Some(List::People(path) | List::Commits(Filter { path, .. })) => Some(path.clone()),
        _ => own,
    };
    let Some(path) = path else {
        return notify(app, crate::app::questions::CHOOSE);
    };
    // On a symbol, its lines.
    let lines = if open.is_none() && !of_people && app.reader.is_none() {
        symbol_lines(&app)
    } else {
        None
    };
    let list = match lines {
        Some(Some(lines)) => List::Commits(Filter {
            lines: Some(lines),
            ..about(path)
        }),
        Some(None) => return notify(app, "this symbol is not committed yet"),
        None if of_people => List::People(path),
        None => List::Commits(about(path)),
    };
    wait_for(notify(app, "asking git…"), list, None)
}

fn widened(path: &Path, own: Option<PathBuf>) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        own
    } else {
        Some(PathBuf::new())
    }
}

/// Lines of the symbol in focus, as they are in the last commit. `None` out of the screens of
/// symbols, and `Some(None)` if the symbol is new.
fn symbol_lines(app: &App) -> Option<Option<(u32, u32)>> {
    let (from, to) = lines_in_focus(app)?;
    let hunks = hunks(app);
    // The ends may be new while the middle is not.
    let mut lines = (from..=to).filter_map(|line| git::committed_line(hunks, line));
    let first = lines.next();
    Some(first.map(|first| (first, lines.next_back().unwrap_or(first))))
}

/// Commits that touched the focused line of the code dialog.
pub(crate) fn show_line_history(app: App) -> App {
    let (Some(reader), Some(version)) = (&app.reader, version(&app)) else {
        return notify(app, "this file is outside the project");
    };
    let line = u32::try_from(reader.line + 1).unwrap_or(u32::MAX);
    let line = match version.hash {
        Some(_) => Some(line),
        None => git::committed_line(hunks(&app), line),
    };
    let Some(line) = line else {
        return notify(app, "this line is not committed yet");
    };
    let filter = Filter {
        lines: Some((line, line)),
        reference: version.hash,
        ..about(version.path)
    };
    wait_for(notify(app, "asking git…"), List::Commits(filter), None)
}

/// Compares the current branch with the branch, tag or commit of the focused row.
pub(super) fn compare(app: App, panel: Panel) -> App {
    let other = match panel.target() {
        Some(Target::List(List::Commits(filter))) => filter.reference.clone(),
        Some(Target::Patch(Shown::Commit(hash), _)) => Some(hash.clone()),
        _ => None,
    };
    match other {
        Some(other) => drill(app, List::Comparison(other), panel),
        None => {
            let app = App {
                panel: Some(panel),
                ..app
            };
            notify(app, "c compares a branch, a tag or a commit")
        }
    }
}

/// Looks for commits with what was typed over a list.
pub(super) fn search(app: App, text: &str, panel: Panel) -> App {
    match Search::parse(text) {
        Some(search) => {
            let filter = Filter {
                search: Some(search),
                ..Filter::default()
            };
            drill(app, List::Commits(filter), panel)
        }
        None => App {
            panel: Some(panel),
            ..app
        },
    }
}

/// Puts what changed in the list on the screen, without moving the focus.
fn refresh(app: &mut App, list: List, reply: &Reply) {
    let Some(panel) = &mut app.panel else {
        return;
    };
    if panel.list.as_ref() != Some(&list) {
        return;
    }
    let new = lists::git(&list, reply, app.now);
    let selected = panel.selected;
    if let Some(narrowed) = panel.narrowed.take() {
        panel.rows = new.rows;
        panel.narrow(&narrowed.text);
    } else {
        panel.rows = new.rows;
    }
    panel.selected = selected.min(panel.rows.len().saturating_sub(1));
    panel.summary = new.summary;
    panel.is_live = new.is_live;
}

/// Time to look again at the Actions. Goes on while their list is open, also below another one.
#[must_use]
pub fn follow(app: App, chain: u64) -> (App, Vec<Effect>) {
    if chain != app.following {
        return (app, Vec::new());
    }
    let mut panels = std::iter::successors(app.panel.as_ref(), |panel| panel.below.as_deref());
    let is_followed = |panel: &Panel| panel.list.as_ref().is_some_and(List::is_followed);
    if !panels.any(is_followed) {
        return (app, Vec::new());
    }
    let live = app.panel.as_ref().filter(|panel| panel.is_live);
    let list = live.and_then(|panel| panel.list.clone());
    let mut effects = vec![Effect::Follow(chain)];
    effects.extend(
        list.filter(List::is_followed)
            .map(|list| Effect::AskGit(Request::Follow(list))),
    );
    (app, effects)
}

/// Asks for the address of what is in focus on the site of the repository.
pub(super) fn open_link(app: App) -> App {
    let Some(project) = app.project.clone() else {
        return app;
    };
    let commit = app.commit.as_ref().map(|view| view.shown.clone());
    let row = app.panel.as_ref().and_then(|panel| match panel.target()? {
        Target::Patch(shown, _) => Some(shown.clone()),
        Target::Place(_)
        | Target::List(_)
        | Target::Pull
        | Target::PullRequest(_)
        | Target::Home
        | Target::Act(_)
        | Target::Review(_)
        | Target::Nowhere => None,
    });
    let page = match (commit.or(row), &app.reader, version(&app)) {
        (Some(Shown::Commit(hash)), ..) => Some(Page::Commit(hash)),
        (Some(_), ..) => None,
        (None, Some(reader), Some(version)) if app.panel.is_none() => {
            let line = u32::try_from(reader.line + 1).ok();
            Some(Page::File(version.path, version.hash, line))
        }
        _ if app.panel.is_some() => None,
        _ => match selection::focused(&app, &project) {
            Some(Hit::File(file)) => {
                let path = project.files[file.0 as usize].path.clone();
                Some(Page::File(path, None, None))
            }
            _ => None,
        },
    };
    match page {
        Some(page) => {
            let mut app = notify(app, "asking git…");
            app.asking.push(Request::Link(page));
            app
        }
        None => notify(app, "O opens a file or a commit on its site"),
    }
}

/// Opens the commit of the focused line of the code dialog.
pub(crate) fn show_commit_of_line(app: App) -> App {
    match commit_of_line(&app) {
        Some(commit) => {
            let hash = commit.hash.clone();
            let about = version(&app).map(|version| version.path);
            patch::open(app, Shown::Commit(hash), about.unwrap_or_default())
        }
        None => match &app.blame {
            Some((_, Err(message))) => {
                let message = message.clone();
                notify(app, message)
            }
            _ if blame(&app).is_some() => notify(app, "this line is not committed yet"),
            _ => notify(app, "git has not answered yet"),
        },
    }
}

/// Opens what changed in the version of the code dialog: its commit or, on the disk, what is
/// not committed.
pub(crate) fn show_changes(app: App) -> App {
    match version(&app) {
        Some(Version { path, hash }) => {
            let is_same = hash.is_none() && app.hunks.is_some() && hunks(&app).is_empty();
            if is_same {
                return notify(
                    app,
                    "the file is as in the last commit · < shows the one before",
                );
            }
            patch::open(app, hash.map_or(Shown::Changes, Shown::Commit), path)
        }
        None => notify(app, "this file is outside the project"),
    }
}

/// Takes the code dialog to an older version of the file, or to a newer one, up to the disk.
pub(crate) fn walk_revisions(mut app: App, older: bool) -> App {
    let Some(file) = app.reader.as_ref().and_then(|reader| reader.file) else {
        return notify(app, "this file is outside the project");
    };
    let path = app
        .project
        .as_ref()
        .map(|project| &project.files[file.0 as usize].path);
    let revisions = match &app.revisions {
        Some((read, revisions)) if Some(read) == path => revisions.clone(),
        _ => return notify(app, "git has not answered yet"),
    };
    // Without changes on the disk, the last commit is what is already on the screen.
    let newest = usize::from(
        app.hunks.is_some()
            && app
                .reader
                .as_ref()
                .is_some_and(|reader| reader.past.is_none())
            && hunks(&app).is_empty(),
    );
    let Some(reader) = &mut app.reader else {
        return app;
    };
    let current = reader.past.as_ref().map(|past| past.index);
    let next = match (current, older) {
        (None, true) => Some(newest),
        (None, false) => return notify(app, "this is the file on the disk"),
        (Some(index), true) => Some(index + 1),
        (Some(index), false) => index.checked_sub(1),
    };
    let Some(index) = next else {
        reader.past = None;
        return app;
    };
    let Some(entry) = revisions.get(index) else {
        return notify(app, "there is no older version");
    };
    let version = Version {
        path: entry.path.clone().or(path.cloned()).unwrap_or_default(),
        hash: Some(entry.commit.hash.clone()),
    };
    app.asking.push(Request::Source(version.clone()));
    reader.in_symbols = false;
    reader.past = Some(Past {
        index,
        count: revisions.len(),
        commit: entry.commit.clone(),
        version,
        source: None,
    });
    app
}

/// Asks what the open dialogs and screens need and has not been asked for.
pub(super) fn ask_missing(app: &mut App) {
    if let Some(version) = version(app)
        && app.blame.as_ref().is_none_or(|(read, _)| *read != version)
        && app.blaming.as_ref() != Some(&version)
    {
        if version.hash.is_none() {
            app.asking.push(Request::Hunks(version.path.clone()));
            app.asking.push(Request::Revisions(version.path.clone()));
        }
        app.blaming = Some(version.clone());
        app.asking.push(Request::Blame(version));
    }
}

/// Everything waiting to be asked.
pub(super) fn take_requests(app: &mut App) -> Vec<Effect> {
    let requests = std::mem::take(&mut app.asking).into_iter();
    requests.map(Effect::AskGit).collect()
}

/// Applies what git answered. What nobody waits for any more is ignored.
#[must_use]
pub fn receive(mut app: App, answer: Answer) -> (App, Vec<Effect>) {
    let mut effects = Vec::new();
    match (answer.request, answer.reply) {
        (Request::Blame(asked), reply) => {
            if app.blaming.as_ref() == Some(&asked) {
                app.blaming = None;
            }
            if version(&app).as_ref() == Some(&asked) {
                let blame = reply.map(|reply| match reply {
                    Reply::Blame(blame) => Arc::new(blame),
                    _ => Arc::default(),
                });
                app.blame = Some((asked, blame));
            }
        }
        (Request::Hunks(path), Ok(Reply::Hunks(hunks))) => app.hunks = Some((path, hunks)),
        (Request::Revisions(path), Ok(Reply::Commits(entries))) => {
            app.revisions = Some((path, Arc::new(entries)));
        }
        // Without them there is nothing to mark or to walk through.
        (Request::Hunks(path), _) => app.hunks = Some((path, Vec::new())),
        (Request::Revisions(path), _) => app.revisions = Some((path, Arc::default())),
        (Request::Source(asked), reply) => {
            let past = app.reader.as_mut().and_then(|reader| reader.past.as_mut());
            if let Some(past) = past.filter(|past| past.version == asked) {
                past.source = match reply {
                    Ok(Reply::Source(source)) => Some(Ok(Arc::new(source))),
                    Ok(_) => None,
                    Err(message) => Some(Err(message)),
                };
            }
            app = crate::reader::scroll(app, 0);
        }
        (Request::Patch(shown), reply) => app = patch::receive(app, &shown, reply),
        (Request::Whole(_, path), Ok(Reply::Patch(patch))) => {
            app.whole = Some((path, Arc::new(patch)));
        }
        (Request::Whole(..), Ok(_)) => {}
        (Request::Whole(..), Err(message)) => app = notify(app, message),
        (Request::Link(_), Ok(Reply::Link(address))) => {
            app = notify(app, format!("opening {address}"));
            effects.push(Effect::OpenLink(address));
        }
        (Request::Link(_), Ok(_)) => {}
        (Request::Link(_), Err(message)) => app = notify(app, message),
        (Request::Follow(list), Ok(reply)) => refresh(&mut app, list, &reply),
        // The next time may work.
        (Request::Follow(_), Err(message)) => app = notify(app, message),
        (Request::List(list), reply) => {
            if app
                .awaiting
                .as_ref()
                .is_some_and(|(asked, _)| *asked == list)
            {
                app = receive_list(app, list, reply);
            }
        }
    }
    effects.append(&mut app.pending);
    (app, effects)
}

fn receive_list(mut app: App, list: List, reply: Result<Reply, String>) -> App {
    let below = app.awaiting.take().and_then(|(_, below)| below);
    app.notice = None;
    let is_tab = below.is_none() && app.panel.as_ref().is_some_and(|panel| panel.tab.is_some());
    let tab = is_tab.then_some(app.tab);
    let panel = match reply {
        Ok(reply) => {
            let panel = lists::git(&list, &reply, app.now);
            if app.is_copy && list == List::Pulls {
                lists::with_way_home(panel)
            } else {
                panel
            }
        }
        Err(message) if is_tab => Panel::new("Git", message, Vec::new()),
        Err(message) => return notify(app, message),
    };
    if panel.rows.is_empty() && !is_tab {
        return notify(app, panel.summary);
    }
    if list.is_followed() {
        // A new chain of looking again: what an older one asks for is ignored.
        app.following += 1;
        app.pending.push(Effect::Follow(app.following));
    }
    app.panel = Some(Panel {
        tab,
        list: Some(list),
        below,
        ..panel
    });
    app
}
