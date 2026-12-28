//! The review of a change: what to look at first, what to read and in which order, what needs
//! no reading and what only a person can answer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use telescope_rs_core::model::{
    ApiChange, ApiKind, Diff, FileId, Level, Project, Pull, Review, ReviewState, Signal, Skip, Step,
};
use telescope_rs_core::paths;
use telescope_rs_core::query::{self, Impact};
use telescope_rs_core::review::act::Verdict;
use telescope_rs_core::review::brief;

use super::{file_row, heading, import_rows, module_row, reason, worrying};
use crate::ask::{List, Shown};
use crate::names;
use crate::panel::{
    About, Button, Detail, Frame, Panel, Part, PullStep, Row, Span, Target, Toggle, Tone,
};
use crate::reviewed::{self, Seen};
use crate::state::ReviewView;

/// New lines that are read well at once: past this, reviews find less.
const SITTING: u32 = 400;
/// How many signals and declarations are listed.
const MOST: usize = 200;
/// How many of who names a declaration are listed under it.
const USERS: usize = 5;
/// How many places of one kind of alert are in the summary.
const PLACES: usize = 5;

/// What no tool answers, asked at the end of every review.
const QUESTIONS: [&str; 6] = [
    "Does it do what was asked, and only that?",
    "Is it the simplest way, and in the right place?",
    "Would the tests fail if this code broke?",
    "Empty, wrong or huge input, and two at once: what happens?",
    "Who may call it, and is what comes from outside checked?",
    "Could you explain it to someone else? If not, it is not ready.",
];

/// The review, with the reading marked, on the tab that `view` asks for. `None` without a
/// comparison.
#[must_use]
pub fn review(
    project: &Project,
    impact: &Impact,
    seen: &Seen,
    view: ReviewView,
    acted: Option<(Tone, &str)>,
) -> Option<Panel> {
    let diff = project.diff.as_ref()?;
    let review = &diff.review;
    let patch = |path: &Path| {
        Some(Target::Patch(
            Shown::Review(diff.base.clone()),
            path.to_path_buf(),
        ))
    };
    let steps = ordered(review, view);
    let api = review.api.iter().filter(|change| is_listed(change)).count();
    let structure = review.new_cycles.len()
        + review.new_violations.len()
        + review.new_module_links.len()
        + review.new_libraries.len();
    let mut tabs = vec![
        (Part::Summary, review.signals.len()),
        (Part::Files, steps.len()),
        (Part::Api, api),
        (Part::Structure, structure),
    ];
    if let Some(pull) = &review.pull {
        tabs.push((Part::Talk, pull.comments.len()));
    }
    // The copy of a pull request has a tab that the project does not.
    let part = tabs
        .iter()
        .map(|&(part, _)| part)
        .find(|&part| part == view.part)
        .unwrap_or_default();

    let mut rows = Vec::new();
    match part {
        Part::Summary => {
            group(&mut rows, size_rows(review));
            group(&mut rows, alert_rows(review, &patch));
            group(&mut rows, coverage_rows(review, &patch));
            group(&mut rows, careful_rows(project, review, seen, &patch));
            group(&mut rows, skipped_rows(review, view, &patch));
            let mut questions = vec![heading("Only you can answer", "")];
            questions.extend(QUESTIONS.map(|question| Row {
                target: Some(Target::Nowhere),
                ..heading(format!("· {question}"), "")
            }));
            group(&mut rows, questions);
        }
        Part::Files => {
            if !steps.is_empty() {
                let title = if view.by_order {
                    "Read in this order: what is used first"
                } else {
                    "Read by risk"
                };
                rows.push(Row {
                    target: Some(Target::Review(Toggle::Order)),
                    ..heading(title, "o: the other order")
                });
            }
            rows.extend(
                steps
                    .iter()
                    .map(|&step| step_row(project, review, seen, view, step, &patch)),
            );
            tell_apart(&mut rows);
            group(&mut rows, skipped_rows(review, view, &patch));
            group(&mut rows, other_rows(diff, &patch));
        }
        Part::Api => group(&mut rows, api_rows(project, review, &patch)),
        Part::Structure => structure_rows(&mut rows, project, review, impact),
        Part::Talk => {
            if let Some(pull) = &review.pull {
                rows = talk_rows(pull);
            }
        }
    }
    if rows.is_empty() {
        rows.push(heading("Nothing here", ""));
    }

    let mut head = Vec::new();
    if let Some(pull) = &review.pull {
        head.push(labeled("Status", state_badges(pull)));
    }
    if let Some(reading) = reading(project, review, seen) {
        head.push(labeled("Read", reading));
    }
    if let Some((tone, said)) = acted {
        head.push(labeled("Sent", vec![Span::new(format!(" {said} "), tone)]));
    }
    let open = review.pull.as_ref().filter(|pull| !pull.is_merged);
    let frame = Frame {
        head,
        buttons: open.map(buttons).unwrap_or_default(),
        tabs,
        part,
        peek: None,
    };
    let title = match &review.pull {
        Some(pull) => format!("Review · PR #{}: {}", pull.number, pull.title),
        None => "Review".into(),
    };
    let mut summary = format!(
        "{} changed since {}",
        names::count(diff.files.len() + diff.others.len(), "file"),
        diff.base,
    );
    if !review.skipped.is_empty() {
        summary = format!("{summary} · {} need no reading", review.skipped.len());
    }
    Some(Panel {
        review: Some(Box::new(frame)),
        ..Panel::new(title, summary, rows)
    })
}

/// A file to read: its mark, its path and why. Beside the changes, only what stands out.
fn step_row(
    project: &Project,
    review: &Review,
    seen: &Seen,
    view: ReviewView,
    step: Step,
    patch: &impl Fn(&Path) -> Option<Target>,
) -> Row {
    let path = &project.files[step.file.0 as usize].path;
    let comments = review.pull.iter().flat_map(|pull| &pull.comments);
    let comments: Vec<_> = comments
        .filter(|comment| comment.path.as_ref() == Some(path))
        .collect();
    let count = match comments.len() {
        0 => String::new(),
        count => names::count(count, "comment"),
    };
    let committed = if review.uncommitted.binary_search(&step.file).is_ok() {
        "not committed"
    } else {
        ""
    };
    let reasons = if view.by_order {
        vec![reason(project, step.file)]
    } else {
        let risk = review.risks.iter().find(|risk| risk.file == step.file);
        risk.map_or_else(Vec::new, |risk| risk.reasons.clone())
    };
    let (done, all) = reviewed::parts_read(seen, review, path);
    // As wide as each other, so that the paths stay in a column.
    let mark_of_reading = if reviewed::is_read(seen, review, path, step.stamp) {
        Span::new("✓    ", Tone::Added)
    } else if done > 0 {
        Span::new(format!("{:<5}", format!("◐ {done}/{all}")), Tone::Warning)
    } else {
        Span::new("○    ", Tone::Plain)
    };

    let signals: Vec<_> = review
        .signals
        .iter()
        .filter(|it| it.path == *path)
        .collect();
    let api: Vec<_> = review
        .api
        .iter()
        .filter(|change| change.path == *path && is_listed(change))
        .collect();
    let clues = (!signals.is_empty()).then(|| format!("⚠ {}", signals.len()));
    let mut why: Vec<Span> = reasons
        .iter()
        .filter(|reason| !reason.is_empty())
        .map(|reason| Span::new(format!("· {reason}"), Tone::Plain))
        .collect();
    why.extend(signals.iter().take(USERS).map(|signal| {
        let line = signal.line.map(|line| format!(", line {line}"));
        let text = format!("⚠ {}{}", signal.kind.describe(), line.unwrap_or_default());
        Span::new(text, Tone::Warning)
    }));
    why.extend(api.iter().take(USERS).map(|change| {
        let text = format!(
            "↳ {}: {}, {} naming it",
            change.name,
            change.kind.describe(),
            names::count(change.users.len(), "file")
        );
        Span::new(text, Tone::Plain)
    }));
    why.extend(comments.iter().take(USERS).map(|comment| {
        let first = comment.text.lines().next().unwrap_or_default();
        Span::new(format!("✎ {}: {first}", comment.author), Tone::Person)
    }));
    let mark = Detail::joined([
        Span::new(clues.unwrap_or_default(), Tone::Warning),
        Span::new(if api.is_empty() { "" } else { "api" }, Tone::Branch),
        Span::new(count.clone(), Tone::Person),
        Span::new(committed, Tone::Warning),
    ]);
    let about = About {
        short: short(path),
        mark: with_lines(mark, review, path),
        why,
        line: signals.iter().find_map(|signal| signal.line),
    };
    let detail = Detail::joined([
        Span::new(count, Tone::Person),
        Span::new(committed, Tone::Warning),
        Span::new(reasons.join(" · "), Tone::Plain),
    ]);
    Row {
        target: patch(path),
        detail: with_lines(detail, review, path),
        marks: vec![mark_of_reading],
        about: Some(Box::new(about)),
        ..heading(path.display().to_string(), "")
    }
}

/// Adds how many lines of the file came and went, each in its color.
fn with_lines(mut detail: Detail, review: &Review, path: &Path) -> Detail {
    let (added, removed) = review.lines_by_file.get(path).copied().unwrap_or_default();
    let counts = [
        (added, format!("+{added}"), Tone::Added),
        (removed, format!("−{removed}"), Tone::Removed),
    ];
    let mut gap = if detail.0.is_empty() { "" } else { " · " };
    for (_, text, tone) in counts.into_iter().filter(|(count, ..)| *count > 0) {
        detail.0.push(Span::new(gap, Tone::Plain));
        detail.0.push(Span::new(text, tone));
        gap = " ";
    }
    detail
}

/// The name of a file with its folder, which tells most files of the same name apart.
fn short(path: &Path) -> String {
    ending(path, 2)
}

/// The last `count` parts of a path.
fn ending(path: &Path, count: usize) -> String {
    let parts: Vec<_> = path.iter().collect();
    let last: PathBuf = parts[parts.len().saturating_sub(count)..].iter().collect();
    paths::slashed(&last)
}

/// Files whose short names are the same get as many folders as it takes to differ.
fn tell_apart(rows: &mut [Row]) {
    for count in 3..8 {
        let shorts = rows.iter().filter_map(|row| row.about.as_deref());
        let mut times: BTreeMap<String, usize> = BTreeMap::new();
        for about in shorts {
            *times.entry(about.short.clone()).or_default() += 1;
        }
        if times.values().all(|&times| times == 1) {
            return;
        }
        for row in rows.iter_mut() {
            if let (Some(about), Some(Target::Patch(_, path))) = (&mut row.about, &row.target)
                && times[&about.short] > 1
            {
                about.short = ending(path, count);
            }
        }
    }
}

/// A line of the header: what it is about, in a column of its own.
fn labeled(label: &str, mut spans: Vec<Span>) -> Vec<Span> {
    spans.insert(0, Span::new(format!("{label:<8}"), Tone::Plain));
    spans
}

/// How much of what asks to be read was read. `None` if nothing does.
fn reading(project: &Project, review: &Review, seen: &Seen) -> Option<Vec<Span>> {
    const WIDTH: usize = 24;
    let to_read = review
        .steps
        .iter()
        .filter(|step| !review.skipped_files.contains(&step.file));
    let (mut all, mut read, mut lines, mut lines_read) = (0, 0, 0, 0);
    for step in to_read {
        let path = &project.files[step.file.0 as usize].path;
        let added = review.added_by_file.get(path).copied().unwrap_or(0);
        all += 1;
        lines += added;
        if reviewed::is_read(seen, review, path, step.stamp) {
            read += 1;
            lines_read += added;
        }
    }
    if all == 0 {
        return None;
    }
    let done = read * WIDTH / all;
    let tone = if read == all {
        Tone::Added
    } else {
        Tone::Warning
    };
    let bar = format!(" {}{}", "█".repeat(done), "░".repeat(WIDTH - done));
    Some(vec![
        Span::new(bar, tone),
        Span::new(
            format!(" {read} of {all} files · {lines_read} of {lines} new lines"),
            Tone::Plain,
        ),
    ])
}

/// How the pull request stands, and the user on it.
fn state_badges(pull: &Pull) -> Vec<Span> {
    let mut marks = Vec::new();
    let mut add = |label: &str, tone| marks.push(Span::new(format!(" {label} "), tone));
    let has = |state| pull.reviews.iter().any(|review| review.state == state);
    if pull.is_merged {
        add("MERGED", Tone::Merged);
    } else if has(ReviewState::ChangesRequested) {
        add("✗ CHANGES REQUESTED", Tone::Refused);
    } else if has(ReviewState::Approved) {
        add("✓ APPROVED", Tone::Approved);
    } else {
        add("● NOT APPROVED YET", Tone::Pending);
    }
    if pull.is_draft {
        add("DRAFT", Tone::Pending);
    }
    if pull.has_conflicts {
        add("CONFLICTS", Tone::Refused);
    }
    let (passed, failed, running) = pull.checks;
    if failed > 0 {
        add(&format!("✗ {failed} CHECKS FAILED"), Tone::Refused);
    } else if running > 0 {
        add(&format!("● {running} CHECKS RUNNING"), Tone::Pending);
    } else if passed > 0 {
        add(&format!("✓ {passed} CHECKS PASSED"), Tone::Approved);
    }
    let yours = pull
        .reviews
        .iter()
        .find(|given| pull.viewer.as_ref() == Some(&given.author));
    if let Some(given) = yours {
        let (label, tone) = verdict_of(given.state);
        let old = if given.is_outdated {
            ", before the last commit"
        } else {
            ""
        };
        add(&format!("you: {label}{old}"), tone);
    }
    marks
}

const fn verdict_of(state: ReviewState) -> (&'static str, Tone) {
    match state {
        ReviewState::Approved => ("✓ approved", Tone::Approved),
        ReviewState::ChangesRequested => ("✗ changes", Tone::Refused),
        ReviewState::Commented => ("✎ commented", Tone::Neutral),
    }
}

/// What the pull request says: its description, its reviewers and its comments.
fn talk_rows(pull: &Pull) -> Vec<Row> {
    let open = |row: Row| Row {
        target: Some(Target::Pull),
        ..row
    };
    let mut rows = vec![open(heading(
        "Description and conversation",
        "enter: all of it",
    ))];
    let reviewers = pull.reviews.iter().map(|given| {
        let (label, tone) = verdict_of(given.state);
        let is_yours = pull.viewer.as_ref() == Some(&given.author);
        let you = if is_yours { " (you)" } else { "" };
        let mut row = badge(
            tone,
            &format!("{label:<11}"),
            format!("{}{you}", given.author),
        );
        if given.is_outdated {
            row.detail = Detail::joined([Span::new("before the last commit", Tone::Warning)]);
        }
        row
    });
    group(&mut rows, reviewers.collect());
    let comments = pull.comments.iter().map(|comment| {
        let place = comment.path.as_ref().map(|path| {
            let line = comment.line.map(|line| format!(":{line}"));
            format!("{}{}", short(path), line.unwrap_or_default())
        });
        let first = comment.text.lines().next().unwrap_or_default();
        open(Row {
            detail: Detail::joined([Span::new(place.unwrap_or_default(), Tone::Plain)]),
            ..heading(format!("{}: {first}", comment.author), "")
        })
    });
    group(&mut rows, comments.collect());
    rows
}

/// What the change does to the files and modules.
fn structure_rows(rows: &mut Vec<Row>, project: &Project, review: &Review, impact: &Impact) {
    let mut structure = worrying(project, review);
    let is_quiet = structure.is_empty()
        && review.added_imports.is_empty()
        && review.removed_imports.is_empty();
    if is_quiet {
        structure.push(heading("Nothing new: no import, cycle or library", ""));
    }
    group(rows, structure);
    group(rows, import_rows(project, review));
    if !review.untested.is_empty() {
        let mut untested = vec![heading("Without a test", "none inside, none imports it")];
        let files = review.untested.iter();
        untested.extend(files.map(|&file| file_row(project, file, String::new())));
        group(rows, untested);
    }
    if !review.duplicates.is_empty() {
        let mut copies = vec![heading("New code that is also elsewhere", "")];
        copies.extend(review.duplicates.iter().map(|copy| {
            let other = names::file(project, copy.other);
            let detail = format!(
                "{} from {} · also {other}:{}",
                names::count(copy.lines as usize, "line"),
                copy.line,
                copy.other_line
            );
            file_row(project, copy.file, detail)
        }));
        group(rows, copies);
    }
    if !impact.modules.is_empty() {
        let mut modules = vec![heading("Modules that import what changed", "")];
        modules.extend(impact.modules.iter().map(|link| module_row(project, link)));
        group(rows, modules);
    }
}

/// What was deleted, or is not code.
fn other_rows(diff: &Diff, patch: &impl Fn(&Path) -> Option<Target>) -> Vec<Row> {
    let skipped = &diff.review.skipped;
    let others: Vec<&PathBuf> = diff
        .others
        .iter()
        .filter(|path| !skipped.iter().any(|(it, _)| it == *path))
        .collect();
    if others.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![heading("Deleted, or not code", "")];
    rows.extend(others.into_iter().map(|path| {
        let counts = with_lines(Detail::default(), &diff.review, path);
        Row {
            target: patch(path),
            about: Some(Box::new(About {
                short: short(path),
                mark: counts.clone(),
                ..About::default()
            })),
            detail: counts,
            ..heading(path.display().to_string(), "")
        }
    }));
    rows
}

/// A row that starts with a badge.
fn badge(tone: Tone, label: &str, text: impl Into<String>) -> Row {
    Row {
        marks: vec![Span::new(format!(" {label} "), tone)],
        ..heading(text, "")
    }
}

/// What a reviewer does.
fn buttons(pull: &Pull) -> Vec<Button> {
    let button = |key, label, tone, target| Button {
        key,
        label,
        tone,
        target,
    };
    let act = |step| Target::Act(step);
    vec![
        button(
            'a',
            "approve",
            Tone::Approved,
            act(PullStep::Write(Verdict::Approve)),
        ),
        button(
            'x',
            "request changes",
            Tone::Refused,
            act(PullStep::Write(Verdict::RequestChanges)),
        ),
        button(
            'c',
            "comment",
            Tone::Neutral,
            act(PullStep::Write(Verdict::Comment)),
        ),
        button('m', "merge", Tone::Merged, act(PullStep::Merge)),
        button(
            'r',
            "runs",
            Tone::Neutral,
            Target::List(List::Actions(Some(pull.head.clone()))),
        ),
    ]
}

/// What may go wrong, by kind, with why it matters said once for each.
fn alert_rows(review: &Review, patch: &impl Fn(&Path) -> Option<Target>) -> Vec<Row> {
    let brief = brief::brief(review);
    if brief.alerts.is_empty() {
        let is_not_all = "it does not say that it is right";
        return vec![heading("Nothing found that may go wrong", is_not_all)];
    }
    let told = format!(
        "{} serious · {} to look at",
        brief.serious,
        brief.alerts.len() - brief.serious
    );
    let mut rows = vec![heading("What may go wrong", told)];
    for alerts in brief.alerts.chunk_by(|a, b| a.kind == b.kind) {
        let Some(kind) = alerts.first().map(|alert| alert.kind) else {
            continue;
        };
        let sign = match kind.level() {
            Level::Serious => "✗",
            Level::Look => "⚠",
        };
        rows.push(heading(format!("{sign} {}", kind.describe()), ""));
        rows.push(heading(format!("  {}", kind.why()), ""));
        rows.extend(alerts.iter().take(PLACES).map(|it| alert_row(it, patch)));
        if alerts.len() > PLACES {
            let more = alerts.len() - PLACES;
            rows.push(heading(format!("    and {more} more, in Files"), ""));
        }
    }
    rows
}

fn alert_row(alert: &Signal, patch: &impl Fn(&Path) -> Option<Target>) -> Row {
    let place = |path: String, line: Option<u32>| match line {
        Some(line) => format!("{path}:{line}"),
        None => path,
    };
    let others = alert.also.iter().take(USERS);
    let others = others.map(|(path, line)| place(short(path), Some(*line)));
    let others: Vec<String> = others.collect();
    let others = if others.is_empty() {
        String::new()
    } else {
        format!("see {}", others.join(", "))
    };
    let mut why = vec![
        Span::new(format!("⚠ {}", alert.kind.describe()), Tone::Warning),
        Span::new(alert.kind.why(), Tone::Plain),
    ];
    why.extend(
        [&alert.text, &others]
            .into_iter()
            .filter(|text| !text.is_empty())
            .map(|text| Span::new(text, Tone::Plain)),
    );
    let about = About {
        short: format!("    {}", place(ending(&alert.path, 1), alert.line)),
        mark: Detail::joined([Span::new(&alert.text, Tone::Plain)]),
        why,
        line: alert.line,
    };
    let path = alert.path.display().to_string();
    Row {
        target: patch(&alert.path),
        detail: Detail::joined([
            Span::new(&alert.text, Tone::Plain),
            Span::new(others, Tone::Plain),
        ]),
        about: Some(Box::new(about)),
        ..heading(format!("    {}", place(path, alert.line)), "")
    }
}

/// The files that ask for more care than the others.
fn careful_rows(
    project: &Project,
    review: &Review,
    seen: &Seen,
    patch: &impl Fn(&Path) -> Option<Target>,
) -> Vec<Row> {
    let brief = brief::brief(review);
    let others = names::count(brief.others, "other file");
    if brief.careful.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![heading("Read in this order", "the riskiest first")];
    let view = ReviewView::default();
    let steps = brief.careful.iter().filter_map(|risk| {
        let mut steps = review.steps.iter();
        steps.find(|step| step.file == risk.file)
    });
    rows.extend(steps.map(|&step| step_row(project, review, seen, view, step, patch)));
    tell_apart(&mut rows);
    if brief.others > 0 {
        rows.push(heading(format!("  and {others}, in Files"), ""));
    }
    rows
}

/// Adds a group of rows, apart from what is above it.
fn group(rows: &mut Vec<Row>, group: Vec<Row>) {
    if !group.is_empty() {
        if !rows.is_empty() {
            rows.push(blank());
        }
        rows.extend(group);
    }
}

fn blank() -> Row {
    heading("", "")
}

/// The files to read, without those that need no reading, in the order asked for.
fn ordered(review: &Review, view: ReviewView) -> Vec<Step> {
    let mut steps: Vec<Step> = review
        .steps
        .iter()
        .filter(|step| !review.skipped_files.contains(&step.file))
        .copied()
        .collect();
    if !view.by_order {
        // One without a note stays at the end, never left out.
        let place = |file: FileId| review.risks.iter().position(|risk| risk.file == file);
        steps.sort_by_key(|step| place(step.file).unwrap_or(usize::MAX));
    }
    steps
}

/// How much there is to read, and who helped to write it.
fn size_rows(review: &Review) -> Vec<Row> {
    let mut rows = Vec::new();
    let lines = review.added_lines;
    if lines > SITTING {
        let sittings = lines.div_ceil(SITTING);
        rows.push(heading(
            format!("Large: {lines} new lines of code, {sittings} sittings of up to {SITTING}"),
            "reviews find less past that",
        ));
    }
    let assisted = &review.assisted;
    if assisted.assisted > 0 {
        rows.push(heading(
            "Written with an assistant",
            format!(
                "{} of {} · {}",
                assisted.assisted,
                names::count(assisted.commits, "commit"),
                assisted.names.join(", ")
            ),
        ));
    }
    rows
}

/// A change inside that nothing names says nothing about its reach.
fn is_listed(change: &ApiChange) -> bool {
    change.kind != ApiKind::Body || !change.users.is_empty()
}

/// What changed for who uses it.
fn api_rows(
    project: &Project,
    review: &Review,
    patch: &impl Fn(&Path) -> Option<Target>,
) -> Vec<Row> {
    let mut rows = Vec::new();
    let listed: Vec<_> = review
        .api
        .iter()
        .filter(|change| is_listed(change))
        .collect();
    if listed.is_empty() {
        return rows;
    }
    rows.push(heading(
        "Public declarations, and who names them",
        "by name",
    ));
    for change in listed.iter().take(MOST) {
        let users = match change.users.len() {
            0 => String::new(),
            count => names::count(count, "file"),
        };
        let breaks = matches!(change.kind, ApiKind::Removed | ApiKind::Signature);
        let tone = if breaks { Tone::Warning } else { Tone::Plain };
        let about = About {
            short: change.name.clone(),
            mark: Detail::joined([
                Span::new(change.kind.describe(), tone),
                Span::new(users.clone(), Tone::Plain),
            ]),
            why: vec![Span::new(format!("· {}", change.kind.describe()), tone)],
            line: Some(change.line),
        };
        rows.push(Row {
            about: Some(Box::new(about)),
            target: patch(&change.path),
            detail: Detail::joined([
                Span::new(change.kind.describe(), tone),
                Span::new(users, Tone::Plain),
                Span::new(change.path.display().to_string(), Tone::Plain),
            ]),
            ..heading(change.name.clone(), "")
        });
        if breaks {
            let files = change.users.iter();
            let files = files.filter_map(|path| query::file_at(project, path));
            rows.extend(files.take(USERS).map(|file| Row {
                text: format!("  ↳ {}", names::file(project, file)),
                ..file_row(project, file, "names it".into())
            }));
            if change.users.len() > USERS {
                let more = change.users.len() - USERS;
                rows.push(heading(format!("  ↳ and {more} more"), ""));
            }
        }
    }
    rows.extend(more(listed.len()));
    rows
}

/// The new lines that no test ran.
fn coverage_rows(review: &Review, patch: &impl Fn(&Path) -> Option<Target>) -> Vec<Row> {
    let Some(coverage) = &review.coverage else {
        return Vec::new();
    };
    let missed: usize = coverage.missed.iter().map(|(_, lines)| lines.len()).sum();
    let stale = if coverage.is_stale {
        " · older than the change"
    } else {
        ""
    };
    let mut rows = vec![heading(
        format!("New lines no test ran: {missed} of {}", coverage.measured),
        format!("{}{stale}", coverage.report.display()),
    )];
    rows.extend(coverage.missed.iter().map(|(path, lines)| {
        let numbers: Vec<String> = lines.iter().take(12).map(u32::to_string).collect();
        let dots = if lines.len() > numbers.len() {
            "…"
        } else {
            ""
        };
        Row {
            target: patch(path),
            ..heading(
                path.display().to_string(),
                format!("lines {}{dots}", numbers.join(", ")),
            )
        }
    }));
    rows
}

/// The files that need no reading, folded into one row.
fn skipped_rows(
    review: &Review,
    view: ReviewView,
    patch: &impl Fn(&Path) -> Option<Target>,
) -> Vec<Row> {
    if review.skipped.is_empty() {
        return Vec::new();
    }
    let kinds = [
        Skip::Generated,
        Skip::Formatting,
        Skip::Moved,
        Skip::Imports,
    ];
    let told: Vec<String> = kinds
        .iter()
        .filter_map(|&kind| {
            let count = review
                .skipped
                .iter()
                .filter(|(_, why)| *why == kind)
                .count();
            (count > 0).then(|| format!("{count} {}", kind.describe()))
        })
        .collect();
    let sign = if view.is_unfolded { "▾" } else { "▸" };
    let files = names::count(review.skipped.len(), "file");
    let mut rows = vec![Row {
        target: Some(Target::Review(Toggle::Skipped)),
        ..heading(
            format!("{sign} No reading needed: {files}"),
            told.join(" · "),
        )
    }];
    if view.is_unfolded {
        rows.extend(review.skipped.iter().map(|(path, why)| Row {
            target: patch(path),
            ..heading(format!("  {}", path.display()), why.describe())
        }));
    }
    rows
}

/// What was left out of a long group.
fn more(count: usize) -> Option<Row> {
    (count > MOST).then(|| heading(format!("  and {} more", count - MOST), ""))
}
