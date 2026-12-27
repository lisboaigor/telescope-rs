//! The keys that answer a question with a list.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use telescope_rs_core::model::{Link, ModuleId, Project};
use telescope_rs_core::query::Impact;
use telescope_rs_core::query::{self, Hit};

use super::notify;
use crate::action::{Action, Direction};
use crate::ask::{Request, Shown};
use crate::panel::{Panel, Part, Target, Toggle};
use crate::reviewed::{self, Seen};
use crate::selection;
use crate::selection::current_file;
use crate::state::dialogs::CommitView;
use crate::state::{App, Effect, Lit, Screen};
use crate::{board, lists, names};

pub(super) fn ask(app: App, project: &Project, action: Action) -> App {
    match action {
        Action::ShowReading => show(app, lists::reading(project), "nothing to read"),
        Action::ShowImpact => impact(app, project),
        Action::MarkPath => path(app, project),
        Action::ShowCycle => match selection::focused(&app, project) {
            Some(Hit::Module(module)) if board::in_cycle(project, module) => {
                show(app, lists::cycle(project, module), "no cycle")
            }
            Some(Hit::Module(_)) => notify(app, "this module is in no cycle"),
            _ => notify(app, "y works on a module marked with ⇄"),
        },
        Action::ShowDiff => diff(app, project),
        Action::ShowCoupling => show(
            app,
            lists::coupling(project),
            "nothing changes together without an import, in the recent history",
        ),
        Action::ShowLibraries => show(app, lists::libraries(project), "no external library"),
        Action::ShowLoose => show(app, lists::loose(project), "no file looks forgotten"),
        Action::ToggleTrail => toggle_trail(app, project),
        Action::ShowTrail => {
            let marks = app.trails.get(&project.root);
            let panel = lists::trail(project, marks.map_or(&[], Vec::as_slice));
            show(app, panel, "no place marked yet: b marks a file")
        }
        _ => app,
    }
}

fn show(app: App, panel: Panel, when_empty: &str) -> App {
    if panel.rows.is_empty() {
        return notify(app, when_empty);
    }
    App {
        panel: Some(panel),
        ..app
    }
}

fn light(app: App, reason: String, modules: &[Link<ModuleId>], reached: &[Link<ModuleId>]) -> App {
    let counts = |links: &[Link<ModuleId>]| {
        let links = links.iter();
        links.map(|link| (link.to, link.weight)).collect()
    };
    App {
        lit: Some(Lit {
            reason,
            modules: counts(modules),
            reached: counts(reached),
        }),
        ..app
    }
}

fn impact(app: App, project: &Project) -> App {
    let Some(focus) = selection::focused(&app, project) else {
        return app;
    };
    let name = names::hit(project, focus);
    let impact = query::impact(project, &selection::files_of(project, focus));
    if impact.files.is_empty() {
        return notify(app, format!("nothing depends on {name}"));
    }
    let panel = lists::impact(project, &name, &impact);
    let app = light(app, format!("blast radius of {name}"), &impact.modules, &[]);
    show(app, panel, "")
}

fn path(app: App, project: &Project) -> App {
    let Some(focus) = selection::focused(&app, project) else {
        return app;
    };
    let Some(mark) = app.mark else {
        let notice = format!(
            "from {} · m on another item shows the path",
            names::hit(project, focus)
        );
        let app = App {
            mark: Some(focus),
            ..app
        };
        return notify(app, notice);
    };
    let app = App { mark: None, ..app };
    if mark == focus {
        return notify(app, "path cancelled");
    }
    let (from, to) = (
        selection::files_of(project, mark),
        selection::files_of(project, focus),
    );
    if from.iter().any(|file| to.contains(file)) {
        return notify(app, "one contains the other: mark two separate places");
    }
    match lists::path(project, (mark, &from), (focus, &to)) {
        Some(panel) => show(app, panel, ""),
        None => {
            let (from, to) = (names::hit(project, mark), names::hit(project, focus));
            notify(app, format!("no import path between {from} and {to}"))
        }
    }
}

fn diff(app: App, project: &Project) -> App {
    let Some(diff) = &project.diff else {
        return notify(app, "open with --diff <branch> to compare");
    };
    let reason = format!("changed since {}", diff.base);
    // On the map, the key turns the lights off too.
    if matches!(app.screen, Screen::Map { .. })
        && app.lit.as_ref().is_some_and(|lit| lit.reason == reason)
    {
        return App { lit: None, ..app };
    }
    let impact = query::impact(project, &diff.files);
    let changed = query::by_module(project, diff.files.iter().copied());
    let base = diff.base.clone();
    let mut app = app;
    app.review.part = Part::Files;
    match review_panel(&app, project, &impact) {
        Some(mut panel) if !diff.files.is_empty() || !diff.others.is_empty() => {
            // Where the reading stopped.
            let unread = panel.rows.iter().position(|row| {
                matches!(row.target, Some(Target::Patch(..)))
                    && !row.marks.iter().any(|mark| mark.text.starts_with('✓'))
            });
            panel.selected = unread.unwrap_or(panel.selected);
            app.asking.push(Request::Patch(Shown::Review(base)));
            light(show(app, panel, ""), reason, &changed, &impact.modules)
        }
        _ => notify(app, format!("nothing {reason}")),
    }
}

fn review_panel(app: &App, project: &Project, impact: &Impact) -> Option<Panel> {
    let empty = Seen::new();
    let seen = app.reviewed.get(&project.root).unwrap_or(&empty);
    let acted = app
        .acted
        .as_ref()
        .map(|(tone, said)| (*tone, said.as_str()));
    lists::review(project, impact, seen, app.review, acted)
}

/// Shows the review another way, with the focus where it was.
pub(super) fn toggle_review(mut app: App, project: &Project, toggle: Toggle) -> App {
    match toggle {
        Toggle::Order => app.review.by_order = !app.review.by_order,
        Toggle::Skipped => app.review.is_unfolded = !app.review.is_unfolded,
    }
    redraw_review(app, project)
}

/// Shows another tab of the review, with the focus on its first row that leads somewhere.
pub(super) fn show_part(mut app: App, project: &Project, part: Part) -> App {
    let Some(diff) = &project.diff else {
        return app;
    };
    app.review.part = part;
    let impact = query::impact(project, &diff.files);
    app.panel = review_panel(&app, project, &impact);
    app
}

/// The review once more, keeping the focus.
pub(super) fn redraw_review(mut app: App, project: &Project) -> App {
    let Some(diff) = &project.diff else {
        return app;
    };
    let (selected, peek) = match &app.panel {
        Some(panel) => match &panel.review {
            Some(frame) => (panel.selected, frame.peek),
            None => return app,
        },
        None => return app,
    };
    let impact = query::impact(project, &diff.files);
    app.panel = review_panel(&app, project, &impact).map(|mut panel| {
        panel.selected = selected.min(panel.rows.len().saturating_sub(1));
        if let Some(frame) = &mut panel.review {
            frame.peek = peek;
        }
        panel
    });
    app
}

/// Opens what the pull request says, over the review.
pub(super) fn show_pull(mut app: App, project: &Project) -> App {
    let pull = project
        .diff
        .as_ref()
        .and_then(|diff| diff.review.pull.as_ref());
    if let Some(pull) = pull {
        app.commit = Some(CommitView {
            shown: Shown::Pull,
            about: PathBuf::new(),
            patch: Some(Ok(Arc::new(lists::pull_text(pull)))),
            line: 0,
            full: None,
        });
    }
    app
}

/// Marks or unmarks the changed file of the focused row of the review.
pub(super) fn toggle_seen(mut app: App, project: &Project) -> (App, Vec<Effect>) {
    let (Some(panel), Some(diff)) = (&app.panel, &project.diff) else {
        return (app, Vec::new());
    };
    let Some(Target::Patch(_, path)) = panel.target() else {
        return (app, Vec::new());
    };
    let review = &diff.review;
    let step = query::file_at(project, path)
        .and_then(|file| review.steps.iter().find(|step| step.file == file));
    let parts = review.parts.get(path).into_iter().flatten().copied();
    let file = step.map(|step| step.stamp);
    let stamps: BTreeSet<u64> = parts.chain(file).collect();
    if stamps.is_empty() {
        return (app, Vec::new());
    }
    let (selected, path) = (panel.selected, path.clone());
    let seen = app.reviewed.entry(project.root.clone()).or_default();
    let is_read = seen.get(&path).is_some_and(|read| stamps.is_subset(read))
        || file.is_some_and(|file| reviewed::is_read(seen, review, &path, file));
    if is_read {
        seen.remove(&path);
    } else {
        seen.insert(path, stamps);
    }
    let effect = Effect::SaveReviewed {
        root: project.root.clone(),
        seen: seen.clone(),
    };
    let impact = query::impact(project, &diff.files);
    app.panel = review_panel(&app, project, &impact).map(|mut panel| {
        panel.selected = selected;
        // On to the next one.
        panel.walk(Direction::Down);
        panel
    });
    (app, vec![effect])
}

fn toggle_trail(mut app: App, project: &Project) -> App {
    let file = match selection::focused(&app, project) {
        Some(Hit::File(file)) => Some(file),
        Some(Hit::Folder(_)) => current_file(project, &app.screen),
        _ => None,
    };
    let Some(file) = file else {
        return notify(app, "b marks a file: open one first");
    };
    let path = &project.files[file.0 as usize].path;
    let marks = app.trails.entry(project.root.clone()).or_default();
    let notice = match marks.iter().position(|mark| mark == path) {
        Some(index) => {
            marks.remove(index);
            format!("{} left the trail", path.display())
        }
        None => {
            marks.push(path.clone());
            format!("{} is on the trail · B lists it", path.display())
        }
    };
    notify(app, notice)
}

/// Request to keep the trail. `None` if nothing was ever marked here.
pub(super) fn saved_trail(app: &App, project: &Project) -> Option<Effect> {
    let marks = app.trails.get(&project.root)?;
    Some(Effect::SaveTrail {
        root: project.root.clone(),
        marks: marks.clone(),
    })
}
