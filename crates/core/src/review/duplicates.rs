//! New code that is also somewhere else in the project.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::Changes;
use super::order::is_test;
use super::reading::{is_generated_by_name, says_generated};
use crate::imports;
use crate::model::{Duplicate, FileId, Language, Project, SymbolKind};
use crate::source::{self, Declaration};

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

/// Copies in the changed `files`, the longest first.
///
/// Only the code of the changed files and of those with something equal is kept: a whole project
/// may not fit comfortably in memory.
#[must_use]
pub fn find(project: &Project, changes: &Changes, files: &[FileId]) -> Vec<Duplicate> {
    let new_lines: HashMap<FileId, &BTreeSet<u32>> = changes
        .new_lines
        .iter()
        .filter_map(|(path, lines)| Some((crate::query::file_at(project, path)?, lines)))
        .collect();
    let read = |file: usize| {
        let file = &project.files[file];
        if file.language == Language::Unknown || is_generated_by_name(&file.path) {
            return Vec::new();
        }
        let text = super::text(&project.root, &file.path);
        if says_generated(&text) {
            return Vec::new();
        }
        significant(&text)
    };
    let changed: Vec<(FileId, Vec<Line>)> = files
        .iter()
        .filter(|&file| new_lines.contains_key(file))
        // Tests are alike because what they prepare is.
        .filter(|file| !is_test(&project.files[file.0 as usize].path))
        .map(|&file| (file, read(file.0 as usize)))
        .collect();

    // The windows with enough that is new, which are looked for.
    let is_new = |file: FileId, window: &[Line]| {
        let new = new_lines.get(&file);
        let fresh = window
            .iter()
            .filter(|(number, _)| new.is_some_and(|new| new.contains(number)));
        fresh.count() >= NEW
    };
    let wanted: HashSet<String> = changed
        .iter()
        .flat_map(|(file, lines)| {
            let windows = lines.windows(WINDOW);
            windows.filter(|window| is_new(*file, window)).map(texts)
        })
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let places = imports::map_in_parallel(&project.files, |file| {
        let lines = read(file.id.0 as usize);
        let windows = lines.windows(WINDOW).enumerate();
        windows
            .filter_map(|(start, window)| {
                let found = wanted.get(&texts(window))?;
                Some((found, (file.id.0 as usize, start)))
            })
            .collect::<Vec<_>>()
    });
    let mut index: HashMap<&String, Vec<(usize, usize)>> = HashMap::new();
    for (window, place) in places.into_iter().flatten() {
        index.entry(window).or_default().push(place);
    }

    let mut others: HashMap<usize, Vec<Line>> = HashMap::new();
    let mut found: Vec<Duplicate> = Vec::new();
    // What is already told, by either side, so that a pair appears once.
    let mut told: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (file, lines) in &changed {
        let own = file.0 as usize;
        let mut start = 0;
        while start + WINDOW <= lines.len() {
            let window = &lines[start..start + WINDOW];
            let other = (is_new(*file, window) && !told.contains(&(own, start)))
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
            let code = others.entry(other).or_insert_with(|| read(other));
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
    name_functions(project, &changed, &new_lines, &mut found);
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
    for copy in copies {
        let Some((_, lines)) = changed.iter().find(|(file, _)| *file == copy.file) else {
            continue;
        };
        if is_test(&project.files[copy.other.0 as usize].path) {
            continue;
        }
        let path = project.root.join(&project.files[copy.file.0 as usize].path);
        let Ok(source) = source::read(&project.languages, &path) else {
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
fn texts(window: &[Line]) -> String {
    let lines: Vec<&str> = window.iter().map(|(_, text)| text.as_str()).collect();
    lines.join("\n")
}

/// Without blank lines, comments, imports and those with only punctuation, and without the
/// indentation.
fn significant(text: &str) -> Vec<Line> {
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
            (says && !is_noise).then(|| (number, line.to_owned()))
        })
        .collect()
}
