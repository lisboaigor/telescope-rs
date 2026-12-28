//! What the change does to what others can use: which public declarations changed, and which
//! files name them.
//!
//! Who uses is found **by name**, without a language server: a file counts when it says the
//! name, and also the name of the type it is a member of. It may count too much with common
//! names, and misses what reaches it under another name.

use crate::model::{ApiChange, ApiKind};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use super::changed::Changed;
use crate::model::{Language, Project, SymbolKind};
use crate::source::{Declaration, Source};
use crate::{imports, query};

/// A declaration that others can use, with what it looks like from outside.
struct Public {
    name: String,
    /// The type it is a member of.
    owner: Option<String>,
    signature: String,
    line: u32,
    last_line: u32,
    /// Something that runs, and not a type.
    is_function: bool,
}

/// The public declarations of the changed files that are not as they were.
pub(super) fn changes(project: &Project, changed: &[Changed<'_>]) -> Vec<ApiChange> {
    let mut found = Vec::new();
    for file in changed {
        // Nobody uses a test, and what is gone with its file is told by who is left.
        let (Some(now), false) = (&file.now, file.is_test) else {
            continue;
        };
        if file.language == Language::Unknown {
            continue;
        }
        let before = file.before.as_ref().map(|code| public(&code.source));
        let is_touched = |item: &Public| {
            let mut lines = file
                .new_lines
                .range(item.line..=item.last_line.max(item.line));
            lines.next().is_some()
        };
        found.extend(compare(
            &file.path,
            &before.unwrap_or_default(),
            &public(&now.source),
            is_touched,
        ));
    }
    // Overloads are told once: the first of each, which is the most important.
    let mut told = BTreeSet::new();
    found.sort_by_key(|change| change.kind);
    found.retain(|change| told.insert((change.path.clone(), change.name.clone())));
    name_users(project, &mut found);
    // A new one that something names is just how code is written.
    found.retain(|change| change.kind != ApiKind::Unused || change.users.is_empty());
    found.sort_by(|a, b| {
        let key = |c: &ApiChange| (c.kind, std::cmp::Reverse(c.users.len()));
        key(a)
            .cmp(&key(b))
            .then_with(|| (&a.path, a.line).cmp(&(&b.path, b.line)))
    });
    found
}

/// What happened to each declaration. Overloads are told apart by their signatures.
fn compare(
    path: &Path,
    before: &[Public],
    now: &[Public],
    is_touched: impl Fn(&Public) -> bool,
) -> Vec<ApiChange> {
    let change = |kind, item: &Public| ApiChange {
        kind,
        path: path.to_path_buf(),
        name: match &item.owner {
            Some(owner) => format!("{owner}.{}", item.name),
            None => item.name.clone(),
        },
        line: item.line,
        users: Vec::new(),
    };
    let same = |a: &Public, b: &Public| a.name == b.name && a.owner == b.owner;
    let mut found = Vec::new();
    for item in now {
        let old: Vec<&Public> = before.iter().filter(|old| same(old, item)).collect();
        if old.iter().any(|old| old.signature == item.signature) {
            // A type changes inside through its members, which are told.
            if item.is_function && is_touched(item) {
                found.push(change(ApiKind::Body, item));
            }
        } else if old.is_empty() {
            // What a type asks for is called through that type.
            if !item.signature.contains("override ") {
                found.push(change(ApiKind::Unused, item));
            }
        } else {
            found.push(change(ApiKind::Signature, item));
        }
    }
    let gone = before
        .iter()
        .filter(|old| !now.iter().any(|item| same(old, item)));
    found.extend(gone.map(|old| change(ApiKind::Removed, old)));
    found
}

fn public(source: &Source) -> Vec<Public> {
    let mut owners: Vec<&Declaration> = Vec::new();
    let mut found = Vec::new();
    for item in &source.outline {
        owners.retain(|owner| owner.depth < item.depth);
        let owner = owners
            .iter()
            .rev()
            .find(|owner| owner.kind != SymbolKind::Module)
            .copied();
        owners.push(item);
        // What an interface declares is public without saying so.
        let is_public =
            item.is_public || owner.is_some_and(|owner| owner.kind == SymbolKind::Interface);
        let is_wanted = matches!(
            item.kind,
            SymbolKind::Function
                | SymbolKind::Method
                | SymbolKind::Class
                | SymbolKind::Struct
                | SymbolKind::Interface
                | SymbolKind::Enum
                | SymbolKind::TypeAlias
        );
        if !is_public || !is_wanted {
            continue;
        }
        let owner = owner.map(|owner| type_name(&owner.name));
        // Whoever creates one names the type.
        if owner.as_ref() == Some(&item.name) {
            continue;
        }
        found.push(Public {
            name: item.name.clone(),
            owner,
            signature: signature(&source.lines, item.line),
            line: item.line,
            last_line: item.last_line,
            is_function: matches!(item.kind, SymbolKind::Function | SymbolKind::Method),
        });
    }
    found
}

/// The type that a declaration is about: `impl Trait for Type<T>` is about `Type`.
pub(super) fn type_name(declared: &str) -> String {
    let name = declared.rsplit(' ').next().unwrap_or_default();
    name.split('<').next().unwrap_or_default().to_owned()
}

/// From the line of the name up to where the body starts, with single spaces.
fn signature(lines: &[String], line: u32) -> String {
    let mut signature = String::new();
    let mut open = 0_i32;
    let first = (line as usize).saturating_sub(1);
    for text in lines.iter().skip(first).take(30) {
        let text = text.trim();
        let mut letters = text.chars().peekable();
        while let Some(letter) = letters.next() {
            match letter {
                '(' => open += 1,
                ')' => open -= 1,
                '{' | ';' if open <= 0 => return words(&signature),
                '=' if open <= 0 && letters.peek() == Some(&'>') => return words(&signature),
                _ => {}
            }
            signature.push(letter);
        }
        if open <= 0 && !signature.trim_end().ends_with([',', '<', '(']) {
            // The clauses of types may be on the next lines, but most end here.
            return words(&signature);
        }
        signature.push(' ');
    }
    words(&signature)
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Fills in who names each change, reading the files of the project once.
fn name_users(project: &Project, changes: &mut [ApiChange]) {
    if changes.is_empty() {
        return;
    }
    let wanted: Vec<(Option<&str>, &str)> = changes
        .iter()
        .map(|change| match change.name.rsplit_once('.') {
            Some((owner, name)) => (Some(owner), name),
            None => (None, change.name.as_str()),
        })
        .collect();
    let said = imports::map_in_parallel(&project.files, |file| {
        if file.language == Language::Unknown {
            return Vec::new();
        }
        let text = super::text(&project.root, &file.path);
        let words: HashSet<&str> = text
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .collect();
        wanted
            .iter()
            .enumerate()
            .filter(|(_, (owner, name))| {
                words.contains(name) && owner.is_none_or(|owner| words.contains(owner))
            })
            .map(|(index, _)| index)
            .collect::<Vec<usize>>()
    });
    let mut users: BTreeMap<usize, Vec<PathBuf>> = BTreeMap::new();
    for (file, found) in project.files.iter().zip(said) {
        for index in found {
            users.entry(index).or_default().push(file.path.clone());
        }
    }
    for (index, mut found) in users {
        let change = &changes[index];
        found.retain(|path| *path != change.path);
        // The name alone, such as `find`, may be of anything: who uses it imports its file. Where
        // files see each other by package, there is no import to ask for.
        let file = query::file_at(project, &change.path).map(|file| file.0 as usize);
        let by_import = file.filter(|&file| {
            !change.name.contains('.')
                && !matches!(project.files[file].language, Language::Added(_))
        });
        if let Some(file) = by_import {
            let importers = &project.imports.importers[file];
            found.retain(|path| {
                query::file_at(project, path).is_some_and(|user| importers.contains(&user))
            });
        }
        found.sort();
        changes[index].users = found;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_stops_where_the_body_starts() {
        let lines = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();
        let rust = lines("pub fn a(\n    x: u8,\n) -> u8 {\n    x\n}");
        assert_eq!(signature(&rust, 1), "pub fn a( x: u8, ) -> u8");
        let csharp = lines("public int Total(int a) => a + 1;");
        assert_eq!(signature(&csharp, 1), "public int Total(int a)");
    }
}
