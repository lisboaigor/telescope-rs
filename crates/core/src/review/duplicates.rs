//! New code that is also somewhere else in the project.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::Changes;
use super::order::is_test;
use super::reading::{is_generated_by_name, says_generated};
use crate::model::{Duplicate, FileId, Language, Project, SourceFile, SymbolKind};
use crate::source::{self, Declaration, Source};

/// Lines of code in a row from which it is a copy, and not how everybody writes.
const WINDOW: usize = 6;
/// How many of them must be new.
const NEW: usize = 3;
/// How much of a function, in percent, makes it a copy.
const MOST_OF_IT: usize = 70;
/// How many copies are told.
const MOST: usize = 50;

/// A line that says something, and its number.
type Line = (u32, String);

/// The new code that is looked for in the other files.
pub(super) struct Wanted<'a> {
    new_lines: HashMap<FileId, &'a BTreeSet<u32>>,
    /// The code of the changed files.
    changed: Vec<(FileId, Vec<Line>)>,
    /// The stretches with enough that is new.
    stretches: HashSet<String>,
    /// The first line of each: most of the others are ruled out by it.
    starts: HashSet<String>,
}

impl Wanted<'_> {
    /// Whether there is nothing to look for.
    pub(super) fn is_empty(&self) -> bool {
        self.stretches.is_empty()
    }
}

/// A stretch that was looked for, with its file and where it starts there.
type Place = (String, (usize, usize));

/// What to look for, of the changed `files`.
///
/// Only the code of the changed files and of those with something equal is kept: a whole project
/// may not fit comfortably in memory.
pub(super) fn wanted<'a>(project: &Project, changes: &'a Changes, files: &[FileId]) -> Wanted<'a> {
    let new_lines: HashMap<FileId, &BTreeSet<u32>> = changes
        .new_lines
        .iter()
        .filter_map(|(path, lines)| Some((crate::query::file_at(project, path)?, lines)))
        .collect();
    let changed: Vec<(FileId, Vec<Line>)> = files
        .iter()
        .filter(|&file| new_lines.contains_key(file))
        // Tests are alike because what they prepare is.
        .filter(|file| !is_test(&project.files[file.0 as usize].path))
        .map(|&file| (file, read(project, file.0 as usize)))
        .collect();
    let (mut stretches, mut starts) = (HashSet::new(), HashSet::new());
    for (file, lines) in &changed {
        let windows = lines.windows(WINDOW);
        for window in windows.filter(|window| is_new(&new_lines, *file, window)) {
            stretches.insert(texts(window));
            starts.insert(window[0].1.clone());
        }
    }
    Wanted {
        new_lines,
        changed,
        stretches,
        starts,
    }
}

fn is_new(new_lines: &HashMap<FileId, &BTreeSet<u32>>, file: FileId, window: &[Line]) -> bool {
    let new = new_lines.get(&file);
    let fresh = window
        .iter()
        .filter(|(number, _)| new.is_some_and(|new| new.contains(number)));
    fresh.count() >= NEW
}

/// The code of a file of the project. Nothing of what a tool wrote.
fn read(project: &Project, file: usize) -> Vec<Line> {
    let file = &project.files[file];
    if !is_written(file) {
        return Vec::new();
    }
    let text = super::text(&project.root, &file.path);
    let lines = significant(&text).into_iter();
    lines
        .map(|(number, line)| (number, line.to_owned()))
        .collect()
}

/// Whether a person wrote it, by its name.
fn is_written(file: &SourceFile) -> bool {
    file.language != Language::Unknown && !is_generated_by_name(&file.path)
}

/// Where a file has something that is wanted.
pub(super) fn in_file(file: &SourceFile, text: &str, wanted: &Wanted<'_>) -> Vec<Place> {
    if wanted.is_empty() || !is_written(file) {
        return Vec::new();
    }
    let lines = significant(text);
    let windows = lines.windows(WINDOW).enumerate();
    windows
        .filter(|(_, window)| wanted.starts.contains(window[0].1))
        .map(|(start, window)| (texts(window), (file.id.0 as usize, start)))
        .filter(|(stretch, _)| wanted.stretches.contains(stretch))
        .collect()
}

/// The copies, the longest first. `places` are in the order of the files.
pub(super) fn find(project: &Project, wanted: &Wanted<'_>, places: Vec<Place>) -> Vec<Duplicate> {
    let Wanted {
        new_lines, changed, ..
    } = wanted;
    let mut index: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    for (window, place) in places {
        index.entry(window).or_default().push(place);
    }

    let mut others: HashMap<usize, Vec<Line>> = HashMap::new();
    let mut found: Vec<Duplicate> = Vec::new();
    // What is already told, by either side, so that a pair appears once.
    let mut told: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (file, lines) in changed {
        let own = file.0 as usize;
        let mut start = 0;
        while start + WINDOW <= lines.len() {
            let window = &lines[start..start + WINDOW];
            let other = (is_new(new_lines, *file, window) && !told.contains(&(own, start)))
                .then(|| index.get(&texts(window)))
                .flatten()
                .and_then(|places| {
                    let mut places = places.iter();
                    places.find(|&&(other, at)| other != own || at.abs_diff(start) >= WINDOW)
                });
            let Some(&(other, at)) = other else {
                start += 1;
                continue;
            };
            let code = others.entry(other).or_insert_with(|| read(project, other));
            let mut length = WINDOW;
            while let (Some(a), Some(b)) = (lines.get(start + length), code.get(at + length))
                && a.1 == b.1
            {
                length += 1;
            }
            told.extend((0..length).map(|offset| (other, at + offset)));
            found.push(Duplicate {
                file: *file,
                line: lines[start].0,
                other: project.files[other].id,
                other_line: code.get(at).map_or(0, |line| line.0),
                lines: u32::try_from(length).unwrap_or(u32::MAX),
                function: None,
            });
            start += length;
        }
    }
    name_functions(project, changed, new_lines, &mut found);
    // The whole functions are the ones that are told.
    found.sort_by_key(|copy| (copy.function.is_none(), std::cmp::Reverse(copy.lines)));
    found.truncate(MOST);
    found
}

/// Fills in the new functions that are copies, by how much of them the copies have.
fn name_functions(
    project: &Project,
    changed: &[(FileId, Vec<Line>)],
    new_lines: &HashMap<FileId, &BTreeSet<u32>>,
    copies: &mut [Duplicate],
) {
    // A file may have many copies.
    let mut sources: HashMap<FileId, Option<Source>> = HashMap::new();
    for copy in copies {
        let Some((_, lines)) = changed.iter().find(|(file, _)| *file == copy.file) else {
            continue;
        };
        if is_test(&project.files[copy.other.0 as usize].path) {
            continue;
        }
        let source = sources.entry(copy.file).or_insert_with(|| {
            let path = project.root.join(&project.files[copy.file.0 as usize].path);
            source::read(&project.languages, &path).ok()
        });
        let Some(source) = source else {
            continue;
        };
        let Some(first) = lines.iter().position(|line| line.0 == copy.line) else {
            continue;
        };
        let copied = &lines[first..(first + copy.lines as usize).min(lines.len())];
        let is_copy = |item: &&Declaration| {
            let inside = |line: &&Line| (item.line..=item.last_line).contains(&line.0);
            let own = lines.iter().filter(inside).count();
            let same = copied.iter().filter(inside).count();
            let is_new = new_lines
                .get(&copy.file)
                .is_some_and(|new| new.contains(&item.line));
            is_new && same >= WINDOW && same * 100 >= own * MOST_OF_IT
        };
        copy.function = source
            .outline
            .iter()
            .filter(|item| matches!(item.kind, SymbolKind::Function | SymbolKind::Method))
            // Every program starts in about the same way.
            .filter(|item| !matches!(&*item.name, "main" | "Main"))
            .find(is_copy)
            .map(|item| item.name.clone());
    }
}

/// The text of a stretch of lines, to be compared.
fn texts<T: AsRef<str>>(window: &[(u32, T)]) -> String {
    let lines: Vec<&str> = window.iter().map(|(_, text)| text.as_ref()).collect();
    lines.join("\n")
}

/// Without blank lines, comments, imports and those with only punctuation, and without the
/// indentation. Nothing if a tool wrote it.
fn significant(text: &str) -> Vec<(u32, &str)> {
    if says_generated(text) {
        return Vec::new();
    }
    let lines = text.lines().zip(1..);
    lines
        .filter_map(|(line, number)| {
            let line = line.trim();
            let is_noise = ["//", "/*", "*", "#", "use ", "pub use ", "import ", "from "]
                .iter()
                .any(|start| line.starts_with(start));
            // `using (var file = Open())` is code.
            let is_noise = is_noise || line.starts_with("using ") && !line.contains(['(', '=']);
            let says = line.chars().any(char::is_alphanumeric);
            (says && !is_noise).then_some((number, line))
        })
        .collect()
}
