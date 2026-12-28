//! The review of a change without a screen: for a terminal, a comment on a pull request, the
//! annotations of GitHub and other programs.

use std::fmt::Write;
use std::path::Path;

use serde_json::{Value, json};
use telescope_rs_core::model::{Diff, FileId, Level, Project, Signal, SignalKind, Skip};
use telescope_rs_core::paths;
use telescope_rs_core::review::brief;

use crate::names::count;

/// How many places of one kind are told to people. The other formats have all of them.
const PLACES: usize = 10;
/// Finds the comment of the last time, to update it.
const MARK: &str = "<!-- tscope review -->";

/// What a review says, for a person or an assistant in a terminal.
#[must_use]
pub fn text(project: &Project, diff: &Diff) -> String {
    let brief = brief::brief(&diff.review);
    let mut text = format!("{}\n", summary(diff));
    // Writing to a `String` does not fail.
    if brief.alerts.is_empty() {
        if !is_empty(diff) {
            text.push_str("\nNothing found that may go wrong. It does not say that it is right.\n");
        }
    } else {
        let _ = writeln!(text, "\nWHAT MAY GO WRONG ({})", levels(diff));
        for (kind, alerts) in by_kind(brief.alerts) {
            let _ = writeln!(text, "{} {}", sign(kind), kind.describe());
            let _ = writeln!(text, "  {}", kind.why());
            for alert in alerts.iter().take(PLACES) {
                let said = [clean(&alert.text), others(alert)].join("  ");
                let _ = writeln!(text, "    {}  {}", place(alert), said.trim());
            }
            if alerts.len() > PLACES {
                let _ = writeln!(text, "    and {} more", alerts.len() - PLACES);
            }
        }
    }
    if !brief.careful.is_empty() {
        text.push_str("\nREAD IN THIS ORDER, THE RISKIEST FIRST\n");
        for (risk, number) in brief.careful.iter().zip(1..) {
            let path = path_of(project, risk.file);
            let _ = writeln!(text, "{number:>3}. {path}  {}", risk.reasons.join(" · "));
        }
        if brief.others > 0 {
            let _ = writeln!(text, "     and {}", count(brief.others, "other file"));
        }
    }
    if !diff.review.skipped.is_empty() {
        text.push_str("\nNO READING NEEDED\n");
        for (why, files) in skipped(diff) {
            let _ = writeln!(text, "  {}: {}", why.describe(), files.join(", "));
        }
    }
    text
}

/// The same, for a comment on a pull request. It starts with a mark, to be found and updated.
#[must_use]
pub fn markdown(project: &Project, diff: &Diff) -> String {
    let brief = brief::brief(&diff.review);
    let mut text = format!("{MARK}\n### What to look at\n\n{}\n", summary(diff));
    if brief.alerts.is_empty() {
        text.push_str("\nNothing found that may go wrong. It does not say that it is right.\n");
    } else {
        let _ = writeln!(text, "\n**What may go wrong** ({})\n", levels(diff));
        for (kind, alerts) in by_kind(brief.alerts) {
            let sign = match kind.level() {
                Level::Serious => "🔴",
                Level::Look => "🟡",
            };
            let _ = writeln!(text, "- {sign} **{}**. {}", kind.describe(), kind.why());
            for alert in alerts.iter().take(PLACES) {
                let _ = write!(text, "  - {}", code(&place(alert)));
                if !alert.text.is_empty() {
                    let _ = write!(text, " {}", code(&alert.text));
                }
                let others = others(alert);
                if !others.is_empty() {
                    let _ = write!(text, " {}", code(&others));
                }
                text.push('\n');
            }
            if alerts.len() > PLACES {
                let _ = writeln!(text, "  - and {} more", alerts.len() - PLACES);
            }
        }
    }
    if !brief.careful.is_empty() {
        text.push_str("\n**Read in this order, the riskiest first**\n\n");
        for (risk, number) in brief.careful.iter().zip(1..) {
            let path = code(&path_of(project, risk.file));
            let _ = writeln!(text, "{number}. {path} {}", risk.reasons.join(" · "));
        }
        if brief.others > 0 {
            let _ = writeln!(text, "\nand {}", count(brief.others, "other file"));
        }
    }
    if !diff.review.skipped.is_empty() {
        let files = count(diff.review.skipped.len(), "file");
        let _ = writeln!(
            text,
            "\n<details><summary>No reading needed: {files}</summary>\n"
        );
        for (why, files) in skipped(diff) {
            let files: Vec<String> = files.iter().map(|file| code(file)).collect();
            let _ = writeln!(text, "- {}: {}", why.describe(), files.join(", "));
        }
        text.push_str("\n</details>\n");
    }
    text
}

/// A line for each alert, that GitHub Actions shows beside the code.
#[must_use]
pub fn annotations(diff: &Diff) -> String {
    let mut text = String::new();
    for alert in &diff.review.signals {
        let level = match alert.kind.level() {
            Level::Serious => "error",
            Level::Look => "warning",
        };
        let line = alert.line.map(|line| format!(",line={line}"));
        let said = [clean(&alert.text), others(alert), alert.kind.why().into()];
        let said: Vec<String> = said.into_iter().filter(|it| !it.is_empty()).collect();
        let _ = writeln!(
            text,
            "::{level} file={}{},title={}::{}",
            property(&paths::slashed(&alert.path)),
            line.unwrap_or_default(),
            property(alert.kind.describe()),
            said.join(" · ").replace('%', "%25"),
        );
    }
    let _ = writeln!(text, "{}", summary(diff));
    text
}

/// All of it, for another program.
#[must_use]
pub fn json(project: &Project, diff: &Diff) -> Value {
    let brief = brief::brief(&diff.review);
    let alerts = brief.alerts.iter().map(|alert| {
        let also = alert.also.iter();
        let also = also.map(|(path, line)| json!({ "path": paths::slashed(path), "line": line }));
        json!({
            "level": match alert.kind.level() {
                Level::Serious => "serious",
                Level::Look => "look",
            },
            "kind": alert.kind,
            "what": alert.kind.describe(),
            "why": alert.kind.why(),
            "path": paths::slashed(&alert.path),
            "line": alert.line,
            "text": alert.text,
            "also": also.collect::<Vec<_>>(),
        })
    });
    let careful = brief
        .careful
        .iter()
        .map(|risk| json!({ "path": path_of(project, risk.file), "reasons": risk.reasons }));
    let skip = diff.review.skipped.iter();
    let skip =
        skip.map(|(path, why)| json!({ "path": paths::slashed(path), "why": why.describe() }));
    json!({
        "base": diff.base,
        "files": diff.files.len() + diff.others.len(),
        "new_lines": diff.review.added_lines,
        "serious": brief.serious,
        "alerts": alerts.collect::<Vec<_>>(),
        "read_first": careful.collect::<Vec<_>>(),
        "other_files": brief.others,
        "skip": skip.collect::<Vec<_>>(),
    })
}

fn is_empty(diff: &Diff) -> bool {
    diff.files.is_empty() && diff.others.is_empty()
}

fn summary(diff: &Diff) -> String {
    if is_empty(diff) {
        return "Nothing changed: there is nothing to review.".into();
    }
    format!(
        "{} changed since {}, with {} of code to read.",
        count(diff.files.len() + diff.others.len(), "file"),
        clean(&diff.base),
        count(diff.review.added_lines as usize, "new line"),
    )
}

fn levels(diff: &Diff) -> String {
    let brief = brief::brief(&diff.review);
    let others = brief.alerts.len() - brief.serious;
    format!("{} serious, {others} to look at", brief.serious)
}

/// The alerts are in the order of their kinds.
fn by_kind(alerts: &[Signal]) -> impl Iterator<Item = (SignalKind, &[Signal])> {
    let groups = alerts.chunk_by(|a, b| a.kind == b.kind);
    groups.filter_map(|group| Some((group.first()?.kind, group)))
}

fn skipped(diff: &Diff) -> Vec<(Skip, Vec<String>)> {
    let kinds = [
        Skip::Generated,
        Skip::Formatting,
        Skip::Moved,
        Skip::Imports,
    ];
    let of = |kind| {
        let files = diff.review.skipped.iter().filter(move |it| it.1 == kind);
        files
            .map(|(path, _)| clean(&paths::slashed(path)))
            .collect()
    };
    let groups = kinds.into_iter().map(|kind| (kind, of(kind)));
    groups
        .filter(|(_, files): &(Skip, Vec<String>)| !files.is_empty())
        .collect()
}

const fn sign(kind: SignalKind) -> &'static str {
    match kind.level() {
        Level::Serious => "✗",
        Level::Look => "!",
    }
}

fn place(alert: &Signal) -> String {
    at(&alert.path, alert.line)
}

fn at(path: &Path, line: Option<u32>) -> String {
    let path = clean(&paths::slashed(path));
    match line {
        Some(line) => format!("{path}:{line}"),
        None => path,
    }
}

fn others(alert: &Signal) -> String {
    let places = alert.also.iter().take(PLACES);
    let places: Vec<String> = places.map(|(path, line)| at(path, Some(*line))).collect();
    if places.is_empty() {
        return String::new();
    }
    format!("see {}", places.join(", "))
}

fn path_of(project: &Project, file: FileId) -> String {
    clean(&paths::slashed(&project.files[file.0 as usize].path))
}

/// What comes from the project does not control the terminal, nor starts a line of its own.
fn clean(text: &str) -> String {
    let clean = |letter: char| if letter.is_control() { ' ' } else { letter };
    text.chars().map(clean).collect()
}

/// Between backticks, where nothing is a link, a mention or HTML.
fn code(text: &str) -> String {
    format!("`{}`", clean(text).replace('`', "'"))
}

/// The value of a property of an annotation.
fn property(text: &str) -> String {
    clean(text)
        .replace('%', "%25")
        .replace(':', "%3A")
        .replace(',', "%2C")
}
