//! Symbols and where they are used, for the languages without a server: from the text of the files.
//! It is approximate: two things with the same name are the same here.

use std::io;

use crate::model::{FileId, Location, Outline, Project, Relations, Symbol, SymbolTarget};
use crate::source;

/// How many places are enough to know who uses a symbol.
const MOST_PLACES: usize = 300;

/// What a file declares.
///
/// # Errors
///
/// If the file cannot be read.
pub fn outline(project: &Project, file: FileId) -> io::Result<Outline> {
    let path = project.root.join(&project.files[file.0 as usize].path);
    let source = source::read(&project.languages, &path)?;
    let mut above: Vec<usize> = Vec::new();
    let symbols = source.outline.into_iter().enumerate().map(|(index, item)| {
        above.truncate(item.depth);
        let parent = above.last().copied();
        above.push(index);
        let line = source.lines.get(item.line.saturating_sub(1) as usize);
        let column = line.and_then(|line| line.find(&item.name)).unwrap_or(0);
        Symbol {
            name: item.name,
            kind: item.kind,
            parent,
            location: Location {
                path: path.clone(),
                line: item.line,
                column: u32::try_from(column + 1).unwrap_or(1),
            },
        }
    });
    Ok(Outline {
        file,
        symbols: symbols.collect(),
    })
}

/// Lines with the name of a symbol, in its file and in those that import it.
#[must_use]
pub fn relations(project: &Project, file: FileId, symbol: &Symbol) -> Relations {
    // `Cart.add` is used as `add`.
    let name = symbol
        .name
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(&symbol.name);
    let importers = &project.imports.importers[file.0 as usize];
    let files = std::iter::once(&file).chain(importers);
    let places = files.flat_map(|&other| {
        let path = project.root.join(&project.files[other.0 as usize].path);
        let bytes = std::fs::read(&path).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let found = text.lines().zip(1..).filter_map(|(line, number)| {
            let column = word_in(line, name)?;
            let is_itself = other == file && number == symbol.location.line;
            (!is_itself).then(|| SymbolTarget {
                label: line.trim().to_owned(),
                file: Some(other),
                location: Location {
                    path: path.clone(),
                    line: number,
                    column: u32::try_from(column + 1).unwrap_or(1),
                },
            })
        });
        found.collect::<Vec<_>>()
    });
    Relations::Mentions(places.take(MOST_PLACES).collect())
}

/// Byte where `word` is in `line`, and is not a part of another one.
fn word_in(line: &str, word: &str) -> Option<usize> {
    let is_letter = |char: char| char.is_alphanumeric() || char == '_';
    let mut places = line.match_indices(word).filter(|_| !word.is_empty());
    let found = places.find(|(at, _)| {
        !line[..*at].ends_with(is_letter) && !line[at + word.len()..].starts_with(is_letter)
    });
    Some(found?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_words_count() {
        assert_eq!(word_in("add_all(add)", "add"), Some(8));
        assert_eq!(word_in("padding", "add"), None);
        assert_eq!(word_in("x", ""), None);
    }
}
