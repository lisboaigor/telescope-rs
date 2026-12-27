//! New code that is also somewhere else in the project.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::Changes;
use crate::imports;
use crate::model::{Duplicate, FileId, Language, Project};

/// Lines of code in a row from which it is a copy, and not how everybody writes.
const WINDOW: usize = 6;
/// How many of them must be new.
const NEW: usize = 3;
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
        if file.language == Language::Unknown {
            return Vec::new();
        }
        significant(&super::text(&project.root, &file.path))
    };
    let changed: Vec<(FileId, Vec<Line>)> = files
        .iter()
        .filter(|&file| new_lines.contains_key(file))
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
            });
            start += length;
        }
    }
    found.sort_by_key(|copy| std::cmp::Reverse(copy.lines));
    found.truncate(MOST);
    found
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
            let says = line.chars().any(char::is_alphanumeric);
            (says && !is_noise).then(|| (number, line.to_owned()))
        })
        .collect()
}
