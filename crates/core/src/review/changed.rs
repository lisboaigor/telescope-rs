//! The changed files as they were in the base and as they are now, read once for everything
//! that compares them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::order::is_test;
use super::{Changes, text};
use crate::git::{PatchKind, PatchLine};
use crate::languages;
use crate::model::{FileId, Language, Languages, Project, ReviewRules};
use crate::source::{self, Source, TokenKind};
use crate::{git, imports, query};

/// A changed file of code.
#[derive(Debug)]
pub(super) struct Changed<'a> {
    /// Relative to the root.
    pub path: PathBuf,
    /// `None` if it is gone.
    pub file: Option<FileId>,
    pub language: Language,
    pub rules: Option<&'a ReviewRules>,
    /// By its name, it only has tests.
    pub is_test: bool,
    /// `None` if it is new.
    pub before: Option<Code>,
    /// `None` if it is gone.
    pub now: Option<Code>,
    /// From 1.
    pub new_lines: BTreeSet<u32>,
    /// The new lines and the ones around where something was taken away.
    pub touched: BTreeSet<u32>,
}

/// The text of a file, with ways of looking at it that keep every byte in its place.
#[derive(Debug, Default)]
pub(super) struct Code {
    pub source: Source,
    /// The lines, joined.
    pub text: String,
    /// The text with the comments blank, and the strings between `"` too.
    pub code: String,
    /// Only the comments.
    pub comments: String,
    /// Where each line starts.
    starts: Vec<usize>,
}

impl Code {
    pub fn new(languages: &Languages, language: Language, text: &str) -> Self {
        let source = source::analyze(languages, Some(language), text);
        let text = source.lines.join("\n");
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
        let mut code = text.clone().into_bytes();
        let mut comments: Vec<u8> = code
            .iter()
            .map(|&byte| if byte == b'\n' { b'\n' } else { b' ' })
            .collect();
        for token in &source.tokens {
            let start = starts[token.line];
            let place = start + token.start..start + token.end;
            if token.kind == TokenKind::Comment {
                comments[place.clone()].copy_from_slice(&code[place.clone()]);
            }
            match token.kind {
                TokenKind::Comment => code[place].fill(b' '),
                // There is still something there: an argument, or the name of a test.
                TokenKind::String => {
                    let (first, last) = (place.start, place.end - 1);
                    code[place].fill(b' ');
                    code[first] = b'"';
                    code[last] = b'"';
                }
                _ => {}
            }
        }
        // Pieces are whole, so no letter was cut in half.
        Self {
            code: String::from_utf8_lossy(&code).into_owned(),
            comments: String::from_utf8_lossy(&comments).into_owned(),
            source,
            text,
            starts,
        }
    }

    /// The line of a byte, from 1.
    pub fn line_of(&self, at: usize) -> u32 {
        let line = self.starts.partition_point(|&start| start <= at);
        u32::try_from(line).unwrap_or(u32::MAX)
    }

    /// The first byte of a line that is counted from 1.
    pub fn start_of(&self, line: u32) -> usize {
        let index = (line as usize).saturating_sub(1);
        self.starts.get(index).copied().unwrap_or(self.text.len())
    }

    /// Whether one of the lines, or the one before them, has a comment.
    pub fn is_explained(&self, first: u32, last: u32) -> bool {
        let from = self.start_of(first.saturating_sub(1).max(1));
        let to = self.start_of(last + 1);
        !self.comments[from..to].trim().is_empty()
    }
}

/// See [`Changed::touched`].
fn touched(lines: &[PatchLine]) -> BTreeMap<PathBuf, BTreeSet<u32>> {
    let mut files: BTreeMap<PathBuf, BTreeSet<u32>> = BTreeMap::new();
    let mut path = PathBuf::new();
    let mut last = 0;
    for line in lines {
        match (line.kind, line.number) {
            (PatchKind::File, _) => {
                path = PathBuf::from(&line.text);
                last = 0;
            }
            (PatchKind::Removed, _) => {
                let places = files.entry(path.clone()).or_default();
                places.extend([last, last + 1]);
            }
            (kind, Some(number)) => {
                last = number;
                if kind == PatchKind::Added {
                    files.entry(path.clone()).or_default().insert(number);
                }
            }
            _ => {}
        }
    }
    files
}

/// Reads both sides of what changed, without the files in `skipped`.
pub(super) fn read<'a>(
    project: &'a Project,
    since: &str,
    changes: &Changes,
    skipped: &BTreeSet<&Path>,
) -> Vec<Changed<'a>> {
    let paths = changes.added.iter().chain(&changes.modified);
    let paths: Vec<&PathBuf> = paths
        .chain(&changes.deleted)
        .filter(|path| !skipped.contains(path.as_path()) && !changes.has_moved(path))
        .collect();
    let touched = touched(&changes.lines);
    let read = imports::map_in_parallel(&paths, |&path| {
        let file = query::file_at(project, path);
        let language = match file {
            Some(file) => project.files[file.0 as usize].language,
            // What is gone was a file of the project by the same rules.
            None if changes.deleted.contains(path) => project.languages.of(path)?,
            None => return None,
        };
        let code = |text: &str| Code::new(&project.languages, language, text);
        let from = changes.moved.get(path);
        let from = from.or_else(|| (!changes.added.contains(path)).then_some(path));
        let before = from.and_then(|from| git::text_at(&project.root, since, from).ok());
        let lines = changes.new_lines.iter().find(|(other, _)| other == path);
        Some(Changed {
            path: path.clone(),
            file,
            language,
            rules: languages::review_rules(&project.languages, language),
            is_test: is_test(path),
            before: before.as_deref().map(code),
            now: file.map(|_| code(&text(&project.root, path))),
            new_lines: lines.map(|(_, lines)| lines.clone()).unwrap_or_default(),
            touched: touched.get(path).cloned().unwrap_or_default(),
        })
    });
    read.into_iter().flatten().collect()
}
