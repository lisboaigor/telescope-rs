//! Builds the lists that answer the bigger questions: where to start, how far a change
//! reaches, what is out of place. The answers come from [`query`]; here they get words.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod review;
pub use review::review;

use telescope_rs_core::git::{
    Comparison, Contributor, Entry, Filter, GraphRow, Patch, PatchKind, RefKind, Reference, Search,
    Worktree,
};
use telescope_rs_core::model::{Commit, FileId, Link, ModuleId, Project, Pull, Review};
use telescope_rs_core::query::{self, Hit, Impact};

use telescope_rs_core::review::actions::{Job, Run, State};
use telescope_rs_core::review::pull;
use telescope_rs_core::trend::Week;

use crate::ask::{List, Reply, Shown};
use crate::commit_graph::{self, Cell, Node};
use crate::names;
use crate::panel::{Detail, Panel, Row, Span, Target, Tone};

/// Files in each group of the reading list.
const READING: usize = 7;

fn file_row(project: &Project, file: FileId, detail: String) -> Row {
    Row {
        about: None,
        text: project.files[file.0 as usize].path.display().to_string(),
        detail: detail.into(),
        target: Some(Hit::File(file).into()),
        lead: Vec::new(),
        marks: Vec::new(),
    }
}

fn module_row(project: &Project, link: &Link<ModuleId>) -> Row {
    Row {
        about: None,
        text: names::module(project, link.to).to_owned(),
        detail: names::count(link.weight as usize, "file").into(),
        target: Some(Hit::Module(link.to).into()),
        lead: Vec::new(),
        marks: Vec::new(),
    }
}

fn heading(text: impl Into<String>, detail: impl Into<String>) -> Row {
    Row {
        about: None,
        text: text.into(),
        detail: detail.into().into(),
        target: None,
        lead: Vec::new(),
        marks: Vec::new(),
    }
}

/// `imported by 48 · 31 commits`.
fn reason(project: &Project, file: FileId) -> String {
    let importers = query::neighbors(project, file).importers.len();
    let commits = project.files[file.0 as usize].commits as usize;
    format!(
        "imported by {importers} · {}",
        names::count(commits, "commit")
    )
}

/// Where to start reading.
#[must_use]
pub fn reading(project: &Project) -> Panel {
    let list = query::reading_list(project, READING);
    let groups = [
        ("Entries: where it starts", list.entries),
        ("Heart: the most imported", list.heart),
        ("Hot: imported and changed a lot", list.hot),
    ];
    let rows = groups
        .into_iter()
        .filter(|(_, files)| !files.is_empty())
        .flat_map(|(title, files)| {
            let files = files
                .into_iter()
                .map(|file| file_row(project, file, reason(project, file)));
            std::iter::once(heading(title, "")).chain(files)
        })
        .collect();
    Panel::new("Where to start", "the files that explain the most", rows)
}

/// How far a change in `name` reaches.
#[must_use]
pub fn impact(project: &Project, name: &str, impact: &Impact) -> Panel {
    let direct = impact.files.iter().filter(|(_, steps)| *steps == 1).count();
    let summary = format!(
        "direct {direct} · total {} · {}",
        impact.files.len(),
        names::count(impact.modules.len(), "module")
    );
    let modules = impact.modules.iter().map(|link| module_row(project, link));
    let files = impact.files.iter().map(|&(file, steps)| {
        let detail = match steps {
            1 => "imports it".into(),
            steps => format!("{steps} steps away"),
        };
        file_row(project, file, detail)
    });
    let rows = std::iter::once(heading("Modules reached", ""))
        .chain(modules)
        .chain([heading("Files, from the closest", "")])
        .chain(files)
        .collect();
    Panel::new(format!("Blast radius of {name}"), summary, rows)
}

/// The way from one item to the other by the imports, trying both directions. `None` if
/// there is none.
#[must_use]
pub fn path(project: &Project, from: (Hit, &[FileId]), to: (Hit, &[FileId])) -> Option<Panel> {
    let name = |hit| names::hit(project, hit);
    let (steps, start, end) = match query::path(project, from.1, to.1) {
        Some(steps) => (steps, from.0, to.0),
        None => (query::path(project, to.1, from.1)?, to.0, from.0),
    };
    let last = steps.len() - 1;
    let rows = steps
        .iter()
        .enumerate()
        .map(|(index, &file)| {
            let detail = if index == last { "" } else { "▼ imports" };
            file_row(project, file, detail.into())
        })
        .collect();
    let summary = format!(
        "{} reaches {} in {}",
        name(start),
        name(end),
        names::count(last, "step")
    );
    Some(Panel::new("Path", summary, rows))
}

/// What holds the cycle of `module` together.
#[must_use]
pub fn cycle(project: &Project, module: ModuleId) -> Panel {
    let links = query::cycle_links(project, module);
    let mut rows = Vec::new();
    for (index, link) in links.iter().enumerate() {
        let title = format!(
            "{} → {}",
            names::module(project, link.from),
            names::module(project, link.to)
        );
        let weak = if index == 0 { " · the weakest" } else { "" };
        let count = names::count(link.pairs.len(), "import");
        rows.push(heading(title, format!("{count}{weak}")));
        rows.extend(link.pairs.iter().map(|&(from, to)| {
            let detail = format!("▼ {}", names::file(project, to));
            file_row(project, from, detail)
        }));
    }
    let summary = "undoing all the imports of one link may undo the cycle";
    Panel::new("Why there is a cycle", summary, rows)
}

/// What did not exist in the base and is worth looking at before reading, the worst first.
fn worrying(project: &Project, review: &Review) -> Vec<Row> {
    let mut rows = Vec::new();
    for cycle in &review.new_cycles {
        let count = names::count(cycle.len(), "file");
        rows.push(heading("⇄ New cycle", count));
        let files = cycle.iter();
        rows.extend(files.map(|&file| file_row(project, file, "in the cycle".into())));
    }
    if !review.new_violations.is_empty() {
        rows.push(heading("Imports that the rules forbid", ""));
        rows.extend(review.new_violations.iter().map(|violation| {
            let to = names::file(project, violation.to);
            let because = violation.because.as_ref();
            let because = because.map_or_else(String::new, |why| format!(" · {why}"));
            file_row(project, violation.from, format!("▼ {to}{because}"))
        }));
    }
    if !review.new_module_links.is_empty() {
        rows.push(heading("New dependencies between modules", ""));
        rows.extend(review.new_module_links.iter().map(|&(from, to)| {
            let to = names::module(project, to);
            Row {
                target: Some(Hit::Module(from).into()),
                ..heading(names::module(project, from), format!("▼ {to}"))
            }
        }));
    }
    if !review.new_libraries.is_empty() {
        rows.push(heading("New external libraries", ""));
        let libraries = review.new_libraries.iter();
        rows.extend(
            libraries.map(|(file, library)| file_row(project, *file, format!("▼ {library}"))),
        );
    }
    rows
}

/// The imports that are new and the ones that are gone.
fn import_rows(project: &Project, review: &Review) -> Vec<Row> {
    let mut rows = Vec::new();
    if !review.added_imports.is_empty() {
        rows.push(heading("New imports", ""));
        rows.extend(review.added_imports.iter().map(|&(from, to)| {
            let to = names::file(project, to);
            file_row(project, from, format!("▼ {to}"))
        }));
    }
    if !review.removed_imports.is_empty() {
        rows.push(heading("Imports that are gone", ""));
        rows.extend(review.removed_imports.iter().map(|(from, to)| {
            let detail = format!("▼ {}", to.display());
            match query::file_at(project, from) {
                Some(file) => file_row(project, file, detail),
                None => heading(from.display().to_string(), detail),
            }
        }));
    }
    rows
}

/// The description and the comments of a pull request, as the dialog of changes shows them.
#[must_use]
pub fn pull_text(pull: &Pull) -> Patch {
    let mut body = format!(
        "#{} {}\n{}\n\n{}",
        pull.number, pull.title, pull.url, pull.body
    );
    for comment in &pull.comments {
        body.push_str("\n\n── ");
        body.push_str(&comment.author);
        if let Some(path) = &comment.path {
            body.push_str(&format!(" on {}", path.display()));
        }
        if let Some(line) = comment.line {
            body.push_str(&format!(":{line}"));
        }
        body.push('\n');
        body.push_str(&comment.text);
    }
    Patch {
        commit: None,
        body,
        lines: Vec::new(),
        is_cut: false,
    }
}

/// Files that change together without importing each other.
#[must_use]
pub fn coupling(project: &Project) -> Panel {
    let rows = query::hidden_coupling(project)
        .into_iter()
        .map(|pair| {
            // Names such as `page.tsx` repeat: the folder tells which one it is.
            let other = &project.files[pair.b.0 as usize].path;
            let start = other.components().count().saturating_sub(2);
            let other: PathBuf = other.components().skip(start).collect();
            let other = other.display();
            let commits = names::count(pair.commits as usize, "commit");
            file_row(project, pair.a, format!("{commits} · with {other}"))
        })
        .collect();
    let summary = "files that change together and do not import each other";
    Panel::new("Hidden coupling", summary, rows)
}

/// Libraries and who uses them. `Enter` goes to the module that uses it the most.
#[must_use]
pub fn libraries(project: &Project) -> Panel {
    let libraries = query::libraries(project);
    let summary = match libraries.len() {
        1 => "1 library from outside the project".to_owned(),
        count => format!("{count} libraries from outside the project"),
    };
    let rows = libraries
        .into_iter()
        .map(|library| {
            let users: Vec<_> = library
                .modules
                .iter()
                .map(|link| names::module(project, link.to))
                .collect();
            let files = names::count(library.files.len(), "file");
            Row {
                text: library.name,
                detail: format!("{files} · {}", users.join(", ")).into(),
                target: library
                    .modules
                    .first()
                    .map(|link| Hit::Module(link.to).into()),
                lead: Vec::new(),
                marks: Vec::new(),
                about: None,
            }
        })
        .collect();
    Panel::new("External libraries", summary, rows)
}

/// Files nobody imports.
#[must_use]
pub fn loose(project: &Project) -> Panel {
    let rows = query::loose_files(project)
        .into_iter()
        .map(|file| {
            let commits = project.files[file.0 as usize].commits as usize;
            file_row(project, file, names::count(commits, "commit"))
        })
        .collect();
    let summary = "nobody imports them: a suspicion, they may be loaded by name";
    Panel::new("Loose files", summary, rows)
}

/// Places the user marked, in the order they were marked.
#[must_use]
pub fn trail(project: &Project, paths: &[PathBuf]) -> Panel {
    let rows = paths
        .iter()
        .map(|path| match query::file_at(project, path) {
            Some(file) => file_row(project, file, reason(project, file)),
            None => heading(path.display().to_string(), "not here any more"),
        })
        .collect();
    Panel::new(
        "Trail",
        "the places you marked · b on a file unmarks it",
        rows,
    )
}

/// Lists that come from git. Without rows, the summary says why.
#[must_use]
pub fn git(list: &List, reply: &Reply, now: i64) -> Panel {
    match (list, reply) {
        (List::Commits(filter), Reply::Commits(entries)) => commits(filter, entries, now),
        (List::People(path), Reply::People(people)) => contributors(path, people, now),
        (_, Reply::Graph(rows)) => graph(rows, now),
        (List::Actions(commit), Reply::Actions(runs)) => runs_of(commit.is_some(), runs, now),
        (_, Reply::Jobs(found)) => jobs(found),
        (_, Reply::JobLog(lines)) => job_log(lines),
        (_, Reply::References(references)) => self::references(references, now),
        (_, Reply::Stashes(stashes)) => {
            let rows = stashes.iter().map(|(name, commit)| Row {
                marks: vec![Span::new(name, Tone::Head)],
                ..commit_row(commit, PathBuf::new(), now)
            });
            let summary = match stashes.len() {
                0 => "nothing was put aside".into(),
                1 => "1 stash · changes put aside".into(),
                count => format!("{count} stashes · changes put aside"),
            };
            Panel::new("Git", summary, rows.collect())
        }
        (_, Reply::Worktrees(trees)) => worktrees(trees),
        (_, Reply::Pulls(found)) => pulls(found),
        (_, Reply::Trend(weeks)) => trend(weeks),
        (_, Reply::Patch(patch)) => {
            let rows = patch_rows(patch, &Shown::Changes);
            let summary = match rows.len() {
                0 => "everything is committed".into(),
                count => format!("{} not committed", names::count(count, "file")),
            };
            Panel::new("Git", summary, rows)
        }
        (List::Comparison(other), Reply::Comparison(found)) => comparison(other, found, now),
        _ => Panel::new("Git", "nothing to show", Vec::new()),
    }
}

/// `+ Claude`, on what an assistant co-wrote.
fn assisted_by(commit: &Commit) -> String {
    let assistant = commit.assistant.as_ref();
    assistant.map_or_else(String::new, |name| format!("+ {name}"))
}

/// A commit, with its author and how long ago.
fn commit_row(commit: &Commit, about: PathBuf, now: i64) -> Row {
    Row {
        about: None,
        text: commit.subject.clone(),
        detail: Detail::joined([
            Span::new(assisted_by(commit), Tone::Tag),
            Span::new(&commit.author, Tone::Person),
            Span::new(names::ago(now, commit.time), Tone::Plain),
        ]),
        target: Some(Target::Patch(Shown::Commit(commit.hash.clone()), about)),
        lead: Vec::new(),
        marks: Vec::new(),
    }
}

fn entry_row(entry: &Entry, about: &Path, now: i64) -> Row {
    let row = commit_row(&entry.commit, about.to_path_buf(), now);
    if entry.added + entry.removed == 0 {
        return row;
    }
    let mut detail = changed(None, entry.added, entry.removed);
    detail.0.push(Span::new(" · ", Tone::Plain));
    detail.0.extend(row.detail.0);
    Row { detail, ..row }
}

/// `new file · +3 −1`.
fn changed(note: Option<&str>, added: impl ToString, removed: impl ToString) -> Detail {
    let mut spans = Vec::new();
    if let Some(note) = note {
        // Without the permissions: `new file mode 100644`.
        let note = note.split(" mode ").next().unwrap_or(note);
        let tone = match note.split(' ').next() {
            Some("new") => Tone::Added,
            Some("deleted") => Tone::Removed,
            _ => Tone::Warning,
        };
        spans.push(Span::new(note, tone));
        spans.push(Span::new(" · ", Tone::Plain));
    }
    spans.push(Span::new(format!("+{}", added.to_string()), Tone::Added));
    spans.push(Span::new(" ", Tone::Plain));
    spans.push(Span::new(
        format!("−{}", removed.to_string()),
        Tone::Removed,
    ));
    Detail(spans)
}

fn commits(filter: &Filter, entries: &[Entry], now: i64) -> Panel {
    let rows: Vec<_> = entries
        .iter()
        .map(|entry| entry_row(entry, &filter.path, now))
        .collect();
    let place = match filter.path.display().to_string() {
        path if path.is_empty() => "the project".into(),
        path => path,
    };
    let title = match (
        &filter.author,
        &filter.lines,
        &filter.reference,
        &filter.search,
    ) {
        (Some(author), ..) => format!("Commits of {author} in {place}"),
        (_, Some((from, to)), ..) if from == to => format!("History of {place}:{from}"),
        (_, Some((from, to)), ..) => format!("History of {place}:{from}-{to}"),
        (_, _, Some(name), _) => format!("Commits of {}", names::reference(name)),
        (_, _, _, Some(search)) => match search {
            Search::Message(text) => format!("Commits about “{text}”"),
            Search::Author(text) => format!("Commits by “{text}”"),
            Search::File(text) => format!("Commits on “{text}”"),
            Search::Change(text) => format!("Commits that add or remove “{text}”"),
            Search::Hash(text) => format!("Commit {text}"),
            Search::Assisted => "Commits co-written by an assistant".into(),
        },
        _ => format!("History of {place}"),
    };
    if entries.is_empty() {
        return Panel::new(title, "no commit found", rows);
    }
    let mut authors: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in entries {
        *authors.entry(&entry.commit.author).or_default() += 1;
    }
    let mut authors: Vec<_> = authors.into_iter().collect();
    authors.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    let times: Vec<_> = entries.iter().map(|entry| entry.commit.time).collect();
    let summary = format!(
        "{} · by {} · {}",
        names::count(entries.len(), "commit"),
        names::authors(&authors),
        names::sparkline(&times)
    );
    Panel::new(title, summary, rows)
}

/// Cells of the bar of a person.
const BAR: usize = 16;

fn contributors(path: &Path, people: &[Contributor], now: i64) -> Panel {
    let total: usize = people.iter().map(|person| person.commits).sum();
    let most = people
        .iter()
        .map(|person| person.commits)
        .max()
        .unwrap_or(1);
    let rows = people
        .iter()
        .map(|person| {
            let filled = (person.commits * BAR).div_ceil(most.max(1));
            let bar = format!("{}{}", "━".repeat(filled), "─".repeat(BAR - filled));
            let count = names::count(person.commits, "commit");
            let share = person.commits * 100 / total.max(1);
            let last = names::ago(now, person.last);
            Row {
                text: person.name.clone(),
                detail: format!("{bar}  {count:>13} {share:>3}%  {last:>14}").into(),
                target: Some(Target::List(List::Commits(Filter {
                    path: path.to_path_buf(),
                    author: Some(person.name.clone()),
                    ..Filter::default()
                }))),
                lead: Vec::new(),
                marks: Vec::new(),
                about: None,
            }
        })
        .collect();
    let title = match path.display().to_string() {
        path if path.is_empty() => "People of the project".into(),
        path => format!("People of {path}"),
    };
    let since = people.iter().map(|person| person.first).min();
    let summary = match since {
        Some(since) => format!(
            "{} · {}, the first one {} · enter shows those of each person",
            names::people(people.len()),
            names::count(total, "commit"),
            names::ago(now, since)
        ),
        None => "no commit touched this yet".into(),
    };
    Panel::new(title, summary, rows)
}

/// A name of a commit, as git writes it whole: `HEAD -> refs/heads/main`.
fn mark(name: &str) -> Span {
    if let Some(head) = name.strip_prefix("HEAD -> ") {
        let head = head.strip_prefix("refs/heads/").unwrap_or(head);
        return Span::new(format!("▸{head}"), Tone::Head);
    }
    let kinds = [
        ("refs/heads/", Tone::Branch),
        ("refs/remotes/", Tone::Remote),
        ("tag: refs/tags/", Tone::Tag),
    ];
    let known = kinds
        .iter()
        .find_map(|&(prefix, tone)| Some(Span::new(name.strip_prefix(prefix)?, tone)));
    known.unwrap_or_else(|| Span::new(name, Tone::Head))
}

fn graph(rows: &[GraphRow], now: i64) -> Panel {
    let nodes: Vec<Node<'_>> = rows
        .iter()
        .map(|row| Node {
            hash: &row.commit.hash,
            parents: &row.parents,
        })
        .collect();
    let lines = commit_graph::draw(&nodes);
    let count = rows.len();
    let rows = rows
        .iter()
        .zip(lines)
        .map(|(row, lead)| {
            let marks = row.refs.iter().map(|name| mark(name));
            Row {
                lead,
                marks: marks.collect(),
                ..commit_row(&row.commit, PathBuf::new(), now)
            }
        })
        .collect();
    let summary = format!("{} of all the branches", names::count(count, "commit"));
    Panel::new("Git", summary, rows)
}

/// `ahead 2, behind 1`, each part with its tone.
fn tracked(track: &str) -> Vec<Span> {
    let parts = track.split_inclusive(", ").map(|part| {
        let tone = if part.contains("ahead") {
            Tone::Added
        } else {
            Tone::Removed
        };
        Span::new(part, tone)
    });
    parts.collect()
}

fn references(references: &[Reference], now: i64) -> Panel {
    let rows = references
        .iter()
        .map(|reference| {
            let commit = &reference.commit;
            let mut detail = Vec::new();
            if let Some((name, track)) = &reference.upstream {
                detail.extend(tracked(track));
                let word = if track.is_empty() { "=" } else { "of" };
                detail.push(Span::new(format!(" {word} "), Tone::Plain));
                detail.push(Span::new(name, Tone::Remote));
                detail.push(Span::new(" · ", Tone::Plain));
            }
            detail.push(Span::new(&commit.author, Tone::Person));
            detail.push(Span::new(" · ", Tone::Plain));
            detail.push(Span::new(names::ago(now, commit.time), Tone::Plain));
            let tone = match reference.kind {
                _ if reference.is_current => Tone::Head,
                RefKind::Branch => Tone::Branch,
                RefKind::Remote => Tone::Remote,
                RefKind::Tag => Tone::Tag,
            };
            Row {
                about: None,
                text: commit.subject.clone(),
                detail: Detail(detail),
                target: Some(Target::List(List::Commits(Filter {
                    reference: Some(reference.name.clone()),
                    ..Filter::default()
                }))),
                lead: vec![Cell {
                    symbol: if reference.is_current { '●' } else { ' ' },
                    lane: 0,
                }],
                marks: vec![Span::new(&reference.name, tone)],
            }
        })
        .collect();
    let summary = match references.first().map(|reference| reference.kind) {
        Some(RefKind::Branch) => format!(
            "{} · ● is the one in use",
            names::count(references.len(), "local branch").replace("branchs", "branches")
        ),
        Some(RefKind::Remote) => "as they were the last time they were fetched".into(),
        Some(RefKind::Tag) => names::count(references.len(), "tag"),
        None => "none".into(),
    };
    Panel::new("Git", summary, rows)
}

fn worktrees(trees: &[Worktree]) -> Panel {
    let rows = trees
        .iter()
        .map(|tree| {
            let name = tree.branch.clone().unwrap_or_else(|| tree.hash.clone());
            Row {
                text: tree.path.display().to_string(),
                detail: match &tree.branch {
                    Some(branch) => Detail(vec![Span::new(branch, Tone::Branch)]),
                    None => "on no branch".into(),
                },
                target: Some(Target::List(List::Commits(Filter {
                    reference: Some(name),
                    ..Filter::default()
                }))),
                lead: Vec::new(),
                marks: Vec::new(),
                about: None,
            }
        })
        .collect();
    let count = names::count(trees.len(), "folder");
    Panel::new("Git", format!("{count} with this repository"), rows)
}

fn pulls(found: &[pull::Listed]) -> Panel {
    let rows = found.iter().map(|pull| {
        let draft = if pull.is_draft { "draft" } else { "" };
        Row {
            text: format!("#{} {}", pull.number, pull.title),
            detail: {
                let mut detail = Detail::joined([
                    Span::new(draft, Tone::Warning),
                    Span::new(&pull.author, Tone::Person),
                ]);
                detail.0.push(Span::new(" → ", Tone::Plain));
                detail.0.push(Span::new(&pull.base_ref_name, Tone::Branch));
                detail
            },
            target: Some(Target::PullRequest(pull.number)),
            lead: Vec::new(),
            marks: vec![decision(&pull.review_decision)],
            about: None,
        }
    });
    let summary = match found.len() {
        0 => "no open pull request".into(),
        pull::MOST => format!(
            "the {} newest open ones · enter reviews one, in a copy",
            pull::MOST
        ),
        count => format!(
            "{} · enter reviews one, in a copy",
            names::count(count, "open pull request")
        ),
    };
    Panel::new("Git", summary, rows.collect())
}

/// What the reviews of a pull request add up to, as a badge of one width.
fn decision(decision: &str) -> Span {
    let (label, tone) = match decision {
        "APPROVED" => (" ✓ approved ", Tone::Approved),
        "CHANGES_REQUESTED" => (" ✗ changes  ", Tone::Refused),
        "REVIEW_REQUIRED" => (" ● review   ", Tone::Pending),
        _ => ("            ", Tone::Plain),
    };
    Span::new(label, tone)
}

/// The sign of how something goes, in its color.
fn sign(state: State) -> Span {
    let (sign, tone) = match state {
        State::Passed => ("✓", Tone::Added),
        State::Failed => ("✗", Tone::Removed),
        State::Running => ("●", Tone::Warning),
        State::Waiting => ("○", Tone::Warning),
        State::Skipped => ("–", Tone::Plain),
    };
    Span::new(sign, tone)
}

/// A list of the Actions, which says when it is asked again by itself.
fn followed(summary: String, rows: Vec<Row>, is_live: bool) -> Panel {
    let summary = if is_live {
        format!("{summary} · updates every 10 s")
    } else {
        summary
    };
    Panel {
        is_live,
        ..Panel::new("Actions", summary, rows)
    }
}

fn runs_of(of_commit: bool, runs: &[Run], now: i64) -> Panel {
    let rows = runs.iter().map(|run| Row {
        about: None,
        text: run.title.clone(),
        detail: Detail::joined([
            Span::new(&run.workflow, Tone::Person),
            Span::new(crate::canvas::fit(&run.branch, 24), Tone::Branch),
            Span::new(names::ago(now, run.time), Tone::Plain),
        ]),
        target: Some(Target::List(List::Jobs(run.id))),
        lead: Vec::new(),
        marks: vec![sign(run.state)],
    });
    let going = runs.iter().filter(|run| run.state.is_going()).count();
    let what = if of_commit {
        "of this commit"
    } else {
        "the newest"
    };
    let summary = match runs.len() {
        0 => format!("no run {what}"),
        count => format!("{} {what} · {going} going", names::count(count, "run")),
    };
    followed(summary, rows.collect(), going > 0)
}

/// Each job, followed by its steps.
fn jobs(found: &[Job]) -> Panel {
    let mut rows = Vec::new();
    for job in found {
        let took = job.seconds.map_or_else(String::new, |seconds| {
            format!("{}m {:02}s", seconds / 60, seconds % 60)
        });
        let is_failed = job.state == State::Failed;
        rows.push(Row {
            about: None,
            text: job.name.clone(),
            detail: if is_failed {
                format!("enter shows the error · {took}").into()
            } else {
                took.into()
            },
            target: Some(if is_failed {
                Target::List(List::JobLog(job.id))
            } else {
                Target::Nowhere
            }),
            lead: Vec::new(),
            marks: vec![sign(job.state)],
        });
        rows.extend(job.steps.iter().map(|(name, state)| Row {
            about: None,
            text: name.clone(),
            detail: "".into(),
            target: Some(Target::Nowhere),
            lead: vec![
                Cell {
                    symbol: ' ',
                    lane: 0,
                };
                3
            ],
            marks: vec![sign(*state)],
        }));
    }
    let going = found.iter().any(|job| job.state.is_going());
    let failed = found
        .iter()
        .filter(|job| job.state == State::Failed)
        .count();
    let summary = format!("{} · {failed} failed", names::count(found.len(), "job"));
    followed(summary, rows, going)
}

/// The end of the log, with the focus on the last line.
fn job_log(lines: &[String]) -> Panel {
    let rows: Vec<_> = lines
        .iter()
        .map(|line| Row {
            target: Some(Target::Nowhere),
            ..heading(line.clone(), "")
        })
        .collect();
    let last = rows.len().saturating_sub(1);
    Panel {
        selected: last,
        ..Panel::new("Log of the failure", "the end of what failed", rows)
    }
}

/// The same list, with the way back to the project on top.
#[must_use]
pub fn with_way_home(panel: Panel) -> Panel {
    let home = Row {
        target: Some(Target::Home),
        ..heading("← Back to the project", "")
    };
    let rows = std::iter::once(home).chain(panel.rows).collect();
    Panel {
        rows,
        selected: 0,
        ..panel
    }
}

/// A row for each file of a diff, with the lines added and removed.
fn patch_rows(patch: &Patch, shown: &Shown) -> Vec<Row> {
    let mut rows: Vec<(String, usize, usize, Option<&str>)> = Vec::new();
    for line in &patch.lines {
        match (line.kind, rows.last_mut()) {
            (PatchKind::File, _) => rows.push((line.text.clone(), 0, 0, None)),
            (PatchKind::Added, Some(row)) => row.1 += 1,
            (PatchKind::Removed, Some(row)) => row.2 += 1,
            (PatchKind::Note, Some(row)) if row.3.is_none() => row.3 = Some(&line.text),
            _ => {}
        }
    }
    rows.into_iter()
        .map(|(path, added, removed, note)| Row {
            detail: changed(note, added, removed),
            target: Some(Target::Patch(shown.clone(), path.clone().into())),
            text: path,
            lead: Vec::new(),
            marks: Vec::new(),
            about: None,
        })
        .collect()
}

fn comparison(other: &str, found: &Comparison, now: i64) -> Panel {
    let files = patch_rows(&found.patch, &Shown::Since(other.to_owned()));
    let summary = format!(
        "{} only here · {} only there · {} changed here since they parted",
        names::count(found.here.len(), "commit"),
        names::count(found.there.len(), "commit"),
        names::count(files.len(), "file")
    );
    let side = |entries: &[Entry]| -> Vec<Row> {
        let entries = entries.iter();
        entries
            .map(|entry| commit_row(&entry.commit, PathBuf::new(), now))
            .collect()
    };
    let mut rows = Vec::new();
    for (title, side) in [
        ("Only on this branch".to_owned(), side(&found.here)),
        (
            format!("Only on {}", names::reference(other)),
            side(&found.there),
        ),
        ("Files changed here".to_owned(), files),
    ] {
        if !side.is_empty() {
            rows.push(heading(title, side.len().to_string()));
            rows.extend(side);
        }
    }
    if rows.is_empty() {
        rows.push(heading("They are the same", ""));
    }
    Panel::new(
        format!("This branch and {}", names::reference(other)),
        summary,
        rows,
    )
}

/// The `Trend` tab before it is asked for.
#[must_use]
pub fn trend_start() -> Panel {
    let row = Row {
        target: Some(Target::List(List::Trend)),
        ..heading("▸ Read the last 8 weeks", "enter · it takes a while")
    };
    Panel::new(
        "Git",
        "size, long and repeated code and cycles, by week",
        vec![row],
    )
}

/// How the project grew, a week in each row, the newest first.
fn trend(weeks: &[Week]) -> Panel {
    let column = |value: usize, before: Option<usize>| {
        let grew = before.map_or(0, |before| value as i64 - before as i64);
        let tone = match grew {
            0 => Tone::Plain,
            ..0 => Tone::Added,
            _ => Tone::Warning,
        };
        let sign = if grew > 0 { "+" } else { "" };
        let grew = if grew == 0 {
            String::new()
        } else {
            format!(" ({sign}{grew})")
        };
        (format!("{value}{grew}"), tone)
    };
    let rows = weeks.iter().enumerate().rev().map(|(index, week)| {
        let before = index.checked_sub(1).map(|index| &weeks[index]);
        let when = match week.ago {
            0 => "now".to_owned(),
            ago => format!("{} ago", names::count(ago as usize, "week")),
        };
        let spans = [
            ("lines ", week.lines, before.map(|w| w.lines)),
            ("long files ", week.long_files, before.map(|w| w.long_files)),
            ("repeated ", week.repeated, before.map(|w| w.repeated)),
            ("in cycles ", week.in_cycles, before.map(|w| w.in_cycles)),
        ]
        .map(|(name, value, before)| {
            let (text, tone) = column(value, before);
            Span::new(format!("{name}{text}"), tone)
        });
        Row {
            detail: Detail::joined(spans),
            target: Some(Target::Nowhere),
            ..heading(format!("{when} · {} files", week.files), "")
        }
    });
    let summary = format!(
        "lines of code · long: over {} · repeated: {} equal lines elsewhere",
        telescope_rs_core::trend::LONG,
        6
    );
    Panel::new("Git", summary, rows.collect())
}
