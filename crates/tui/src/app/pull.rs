//! Approving, commenting, refusing and merging the pull request under review, each one after a
//! confirmation.

use std::sync::Arc;

use telescope_rs_core::review::act::{Act, Method, Standing, Verdict};

use crate::app::questions;
use crate::panel::{Panel, PullStep, Row, Span, Target, Tone, Writing};
use crate::reviewed::{self, Seen};
use crate::state::{App, Effect};
use telescope_rs_core::model::{GivenReview, ReviewState};

/// The pull request under review: its number, its address and the commit that was read.
fn under_review(app: &App) -> Option<(u64, String, String)> {
    let diff = app.project.as_ref()?.diff.as_ref()?;
    let pull = diff.review.pull.as_ref()?;
    Some((pull.number, pull.url.clone(), pull.head.clone()))
}

/// Takes a step of those rows of the review, from the list `from`.
pub(super) fn step(mut app: App, step: PullStep, mut from: Panel) -> (App, Vec<Effect>) {
    let Some((number, url, head)) = under_review(&app) else {
        app.panel = Some(from);
        return (app, Vec::new());
    };
    let mut effects = Vec::new();
    let asks = matches!(
        step,
        PullStep::Write(Verdict::Approve) | PullStep::Confirm(_)
    );
    match step {
        PullStep::Write(verdict) => app.panel = Some(message(number, verdict, from)),
        PullStep::Confirm(method) => app.panel = Some(typed_number(number, method, from)),
        PullStep::Merge => {
            app.panel = Some(asking(number, from));
            effects.push(Effect::PullStanding(url));
        }
        PullStep::Back => app.panel = from.below.take().map(|below| *below),
        PullStep::Send(act) => {
            // The review is below the steps that led here.
            while let Some(below) = from.below.take() {
                from = *below;
            }
            app.panel = Some(from);
            if app.is_sending {
                app.notice = Some("still sending the last one".into());
            } else {
                app.is_sending = true;
                app.notice = Some(format!("sending to the pull request #{number}…"));
                effects.push(Effect::ActOnPull { url, head, act });
            }
        }
    }
    // What was not read is said before anything goes out.
    if let (true, Some(warning)) = (asks, unread(&app))
        && let Some(panel) = &mut app.panel
    {
        panel.rows.push(Row::heading(warning, ""));
    }
    (app, effects)
}

/// How much of the review was not read here.
fn unread(app: &App) -> Option<String> {
    let project = app.project.as_ref()?;
    let review = &project.diff.as_ref()?.review;
    let empty = Seen::new();
    let seen = app.reviewed.get(&project.root).unwrap_or(&empty);
    let to_read = review
        .steps
        .iter()
        .filter(|step| !review.skipped_files.contains(&step.file));
    let (mut all, mut unread) = (0, 0);
    for step in to_read {
        let path = &project.files[step.file.0 as usize].path;
        all += 1;
        unread += usize::from(!reviewed::is_read(seen, review, path, step.stamp));
    }
    (unread > 0).then(|| format!("⚠ {unread} of {all} files to read were not marked as read"))
}

const fn title(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Approve => "Approve",
        Verdict::RequestChanges => "Request changes",
        Verdict::Comment => "Comment",
    }
}

const fn way(method: Method) -> &'static str {
    match method {
        Method::Merge => "Merge with a merge commit",
        Method::Squash => "Squash and merge",
        Method::Rebase => "Rebase and merge",
    }
}

fn dialog(title: String, summary: impl Into<String>, rows: Vec<Row>, below: Panel) -> Panel {
    Panel {
        below: Some(Box::new(below)),
        ..Panel::new(title, summary, rows)
    }
}

/// Where the message of a review is typed.
fn message(number: u64, verdict: Verdict, below: Panel) -> Panel {
    let summary = match verdict {
        Verdict::Approve => "a message, if you want one · enter goes on · esc gives up",
        _ => "write the message · enter goes on · esc gives up",
    };
    Panel {
        typing: Some(String::new()),
        writing: Some(Writing::Message(verdict)),
        ..dialog(
            format!("{} #{number}", title(verdict)),
            summary,
            Vec::new(),
            below,
        )
    }
}

fn typed_number(number: u64, method: Method, below: Panel) -> Panel {
    let summary = format!("type {number} and press enter to do it · esc gives up");
    Panel {
        typing: Some(String::new()),
        writing: Some(Writing::Number(method)),
        ..dialog(
            format!("{} #{number}", way(method)),
            summary,
            Vec::new(),
            below,
        )
    }
}

fn asking(number: u64, below: Panel) -> Panel {
    Panel {
        awaits_standing: true,
        ..dialog(
            format!("Merge #{number}"),
            "asking GitHub…",
            Vec::new(),
            below,
        )
    }
}

/// Enter on what was typed in one of those.
pub(super) fn typed(mut app: App, text: &str, mut panel: Panel) -> App {
    let Some((number, ..)) = under_review(&app) else {
        return app;
    };
    match panel.writing {
        Some(Writing::Message(verdict)) => {
            let message = text.trim();
            if message.is_empty() && verdict != Verdict::Approve {
                panel.typing = Some(String::new());
                app.notice = Some("it needs a message".into());
                app.panel = Some(panel);
                return app;
            }
            app.panel = Some(confirm(number, verdict, message, panel));
        }
        Some(Writing::Number(method)) if text.trim() == number.to_string() => {
            return send(app, Act::Merge(method), panel);
        }
        Some(Writing::Number(_)) => {
            app.notice = Some(format!("not merged: that is not {number}"));
            app.panel = panel.below.take().map(|below| *below);
        }
        None => app.panel = Some(panel),
    }
    app
}

/// Keeps what is to be sent for [`super::update`] to hand out.
fn send(app: App, act: Act, from: Panel) -> App {
    let (mut app, effects) = step(app, PullStep::Send(act), from);
    app.pending.extend(effects);
    app
}

/// `No` is in focus: a second Enter in a hurry does nothing.
fn confirm(number: u64, verdict: Verdict, message: &str, from: Panel) -> Panel {
    let row = |text: &str, step| Row {
        target: Some(Target::Act(step)),
        ..Row::heading(text, "")
    };
    let tone = match verdict {
        Verdict::Approve => Tone::Approved,
        Verdict::RequestChanges => Tone::Refused,
        Verdict::Comment => Tone::Neutral,
    };
    let act = Act::Review {
        verdict,
        message: message.to_owned(),
    };
    let mut rows = Vec::new();
    if !message.is_empty() {
        rows.push(Row::heading(format!("“{message}”"), ""));
    }
    rows.push(row("No, go back", PullStep::Back));
    rows.push(Row {
        marks: vec![Span::new(format!(" {} ", title(verdict)), tone)],
        ..row(
            &format!("Yes, {}", title(verdict).to_lowercase()),
            PullStep::Send(act),
        )
    });
    let below = from
        .below
        .map_or_else(|| Panel::new("Review", "", Vec::new()), |below| *below);
    dialog(
        format!("{} #{number}", title(verdict)),
        "it is published at GitHub, with your name",
        rows,
        below,
    )
}

/// How the pull request stands arrived: offers the ways of merging it.
#[must_use]
pub fn standing(mut app: App, answer: Result<Standing, String>) -> App {
    if !app
        .panel
        .as_ref()
        .is_some_and(|panel| panel.awaits_standing)
    {
        return app;
    }
    let Some(mut panel) = app.panel.take() else {
        return app;
    };
    panel.awaits_standing = false;
    let standing = match answer {
        Ok(standing) => standing,
        Err(message) => {
            panel.summary = message;
            app.panel = Some(panel);
            return app;
        }
    };
    let (passed, failed, running) = standing.checks;
    let checks = format!("{passed} passed · {failed} failed · {running} not done");
    let reviews = match standing.decision.as_str() {
        "APPROVED" => "approved",
        "CHANGES_REQUESTED" => "changes were requested",
        "REVIEW_REQUIRED" => "a review is still required",
        _ => "none is required",
    };
    let mut rows = vec![
        Row::heading("Checks", checks),
        Row::heading("Reviews", reviews),
    ];
    let stopped = match &standing {
        it if !it.is_open => Some("it is not open any more"),
        it if it.is_draft => Some("it is a draft"),
        it if it.has_conflicts => Some("it has conflicts with its base"),
        it if it.methods.is_empty() => Some("the repository allows no way of merging it"),
        _ => None,
    };
    match stopped {
        Some(reason) => rows.push(Row::heading("Cannot be merged", reason)),
        None => rows.extend(standing.methods.iter().map(|&method| Row {
            target: Some(Target::Act(PullStep::Confirm(method))),
            ..Row::heading(format!("{} into {}", way(method), standing.base), "")
        })),
    }
    rows.push(Row {
        target: Some(Target::Act(PullStep::Back)),
        ..Row::heading("Go back", "")
    });
    let back = rows.len() - 1;
    let summary = if failed > 0 {
        "some checks failed: GitHub still decides whether it can go in"
    } else {
        "GitHub applies the rules of the branch"
    };
    app.panel = Some(Panel {
        rows,
        selected: back,
        summary: summary.into(),
        ..panel
    });
    app
}

/// What was sent arrived, or was refused. It stays written on the review.
#[must_use]
pub fn sent(mut app: App, act: &Act, answer: Result<(), String>) -> App {
    let (done, not_done, tone) = match act {
        Act::Review { verdict, .. } => match verdict {
            Verdict::Approve => ("✓ you approved it", "approval", Tone::Approved),
            Verdict::RequestChanges => ("✗ you requested changes", "request", Tone::Refused),
            Verdict::Comment => ("✎ your comment was published", "comment", Tone::Neutral),
        },
        Act::Merge(_) => ("⇥ merged by you", "merge", Tone::Merged),
    };
    app.is_sending = false;
    let (tone, said) = match answer {
        Ok(()) => {
            record(&mut app, act);
            (tone, done.to_owned())
        }
        Err(message) => (
            Tone::Refused,
            format!("✗ {not_done} not sent, nothing was done: {message}"),
        ),
    };
    app.notice = Some(said.clone());
    app.acted = Some((tone, said));
    match app.project.clone() {
        Some(project) => questions::redraw_review(app, &project),
        None => app,
    }
}

/// Puts on the pull request what was just done, without asking GitHub again.
fn record(app: &mut App, act: &Act) {
    let Some(project) = &mut app.project else {
        return;
    };
    let project = Arc::make_mut(project);
    let pull = project
        .diff
        .as_mut()
        .and_then(|diff| diff.review.pull.as_mut());
    let Some(pull) = pull else {
        return;
    };
    let state = match act {
        Act::Merge(_) => {
            pull.is_merged = true;
            return;
        }
        Act::Review { verdict, .. } => match verdict {
            Verdict::Approve => ReviewState::Approved,
            Verdict::RequestChanges => ReviewState::ChangesRequested,
            Verdict::Comment => ReviewState::Commented,
        },
    };
    let author = pull.viewer.get_or_insert_with(|| "you".into()).clone();
    pull.record_review(GivenReview {
        author,
        state,
        is_outdated: false,
    });
}
