//! Finds what the changes of a branch do to the project, with what is not committed. The base
//! is read from git, without checking anything out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::thread;

use crate::git::{self, PatchLine};
use crate::imports::Reading;
use crate::model::{ApiKind, FileId, Project, Review, Risk, Signal, SignalKind};
use crate::rules;

pub mod act;
pub mod actions;
pub mod api;
pub mod brief;
mod calls;
mod changed;
mod checks;
pub mod copy;
pub mod coverage;
mod dependencies;
mod duplicates;
pub mod order;
pub mod parts;
pub mod pull;
pub mod reading;
pub mod signals;
pub mod structure;
mod sweep;
mod words;

/// What changed, as git tells it. Paths are relative to the root.
#[derive(Debug, Clone, Default)]
pub struct Changes {
    /// Files that did not exist in the base.
    pub added: BTreeSet<PathBuf>,
    /// Where each file that moved was, by where it is now. They are also in `deleted` and `added`.
    pub moved: BTreeMap<PathBuf, PathBuf>,
    /// Files that are in both and differ.
    pub modified: BTreeSet<PathBuf>,
    /// Files that are gone.
    pub deleted: BTreeSet<PathBuf>,
    /// Of those, the ones that are not committed.
    pub uncommitted: BTreeSet<PathBuf>,
    /// Lines that are new, from 1, by file.
    pub new_lines: Vec<(PathBuf, BTreeSet<u32>)>,
    /// The changes themselves, all of them.
    pub lines: Vec<PatchLine>,
}

impl Changes {
    /// Whether a file that is gone is somewhere else now.
    pub(crate) fn has_moved(&self, path: &Path) -> bool {
        self.moved.values().any(|from| from == path)
    }
}

/// Looks at `files`, the changed ones of the project. `readings` is what was already read of
/// its files; it may be empty.
#[must_use]
pub fn analyze(
    project: &Project,
    readings: &[Reading],
    since: &str,
    changes: &Changes,
    files: &[FileId],
) -> Review {
    let uncommitted = files.iter().copied().filter(|&file| {
        changes
            .uncommitted
            .contains(&project.files[file.0 as usize].path)
    });
    let mut parts: BTreeMap<PathBuf, Vec<u64>> = BTreeMap::new();
    let mut added_by_file: BTreeMap<PathBuf, u32> = BTreeMap::new();
    let mut lines_by_file: BTreeMap<PathBuf, (u32, u32)> = BTreeMap::new();
    let sides = reading::by_file(&changes.lines);
    let skipped = reading::skipped(&project.root, &sides, &changes.moved);
    // Only of code: data and texts would make any change look huge.
    for part in parts::parts(&changes.lines) {
        if signals::is_code(&part.path) && !skipped.iter().any(|(path, _)| *path == part.path) {
            *added_by_file.entry(part.path.clone()).or_default() += part.added;
        }
        let lines = lines_by_file.entry(part.path.clone()).or_default();
        *lines = (lines.0 + part.added, lines.1 + part.removed);
        parts.entry(part.path).or_default().push(part.stamp);
    }
    let report = rules::read(&project.root)
        .ok()
        .and_then(|rules| rules.coverage);
    let left_out = skipped.iter().map(|(path, _)| path.as_path()).collect();
    let changed = changed::read(project, since, changes, &left_out);
    // The slow ones do not depend on each other: they run at the same time.
    let (mut review, swept, untested, packages) = thread::scope(|scope| {
        let swept = scope.spawn(|| sweep::sweep(project, changes, &changed, files));
        let packages = scope.spawn(|| dependencies::new(&project.root, since, &changes.lines));
        let untested = scope.spawn(|| order::untested(project, files));
        let review = Review {
            since: since.to_owned(),
            parts,
            added_lines: added_by_file.values().sum(),
            added_by_file,
            lines_by_file,
            coverage: coverage::read(&project.root, report.as_deref(), &changes.new_lines),
            assisted: git::assisted(&project.root, since).unwrap_or_default(),
            skipped,
            uncommitted: uncommitted.collect(),
            steps: order::steps(project, files),
            ..Review::default()
        };
        let review = structure::compare(project, readings, changes, review);
        (
            review,
            finished(swept),
            finished(untested),
            finished(packages),
        )
    });
    review.api = swept.api;
    review.duplicates = swept.duplicates;
    review.untested = untested;
    review.skipped_files = files
        .iter()
        .copied()
        .filter(|&file| {
            let path = &project.files[file.0 as usize].path;
            review.skipped.iter().any(|(skipped, _)| skipped == path)
        })
        .collect();
    let others = [swept.calls, packages].concat();
    review.signals = signals::find(project, changes, &changed, &review, others);
    review.risks = risks(project, changes, &review);
    review
}

/// The result of a part of the analysis. A panic in it goes on in who asked.
fn finished<T>(part: thread::ScopedJoinHandle<'_, T>) -> T {
    part.join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// What asks for care in each file to be read, the most first.
fn risks(project: &Project, changes: &Changes, review: &Review) -> Vec<Risk> {
    let rules = rules::read(&project.root).unwrap_or_default();
    let own_words = rules.sensitive;
    let mut risks: Vec<Risk> = review
        .steps
        .iter()
        .map(|step| {
            let id = step.file;
            let path = &project.files[id.0 as usize].path;
            let mut score = 0;
            let mut reasons = Vec::new();
            let mut add = |points: u32, reason: String| {
                score += points;
                reasons.push(reason);
            };
            if let Some(area) = reading::sensitive(path, &own_words) {
                add(30, area.to_owned());
            }
            let signals = review.signals.iter().filter(|s| s.path == *path).count();
            if signals > 0 {
                add(20 + signals as u32, count(signals, "alert"));
            }
            let broken = review.new_violations.iter().any(|v| v.from == id)
                || review.new_cycles.iter().any(|cycle| cycle.contains(&id));
            if broken {
                add(40, "breaks the structure".to_owned());
            }
            let changed = review
                .api
                .iter()
                .filter(|change| change.path == *path && change.kind <= ApiKind::Signature);
            let users: BTreeSet<&PathBuf> = changed.flat_map(|change| &change.users).collect();
            let users = users.len();
            if users > 0 {
                add(
                    25 + users.min(25) as u32,
                    format!("changes what {} may use", count(users, "file")),
                );
            }
            if review.untested.contains(&id) {
                add(10, "no test".to_owned());
            }
            let importers = project.imports.importers[id.0 as usize].len();
            if importers >= 10 {
                add(10, format!("imported by {importers}"));
            }
            let new = changes.new_lines.iter().find(|(other, _)| other == path);
            let new = new.map_or(0, |(_, lines)| lines.len());
            if new > 0 {
                add(new.div_ceil(50).min(20) as u32, count(new, "new line"));
            }
            Risk {
                file: id,
                score,
                reasons,
            }
        })
        .collect();
    // Ties keep the order of reading.
    risks.sort_by_key(|risk| std::cmp::Reverse(risk.score));
    risks
}

fn count(how_many: usize, what: &str) -> String {
    let s = if how_many == 1 { "" } else { "s" };
    format!("{how_many} {what}{s}")
}

fn signal(kind: SignalKind, path: &Path, line: Option<u32>, text: String) -> Signal {
    Signal {
        kind,
        path: path.to_path_buf(),
        line,
        text,
        also: Vec::new(),
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Text of a file of the project. Empty if it cannot be read.
fn text(root: &Path, path: &Path) -> String {
    let bytes = std::fs::read(root.join(path)).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}
