//! Who still calls a function the way it was: files that did not change, with calls that
//! fitted a declaration of the base and fit none of now.
//!
//! It is told by how many arguments there are, without types, so it says nothing when in doubt.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::RangeInclusive;
use std::path::PathBuf;

use super::api::type_name;
use super::changed::{Changed, Code};
use super::signal;
use crate::imports;
use crate::model::{FileId, Language, Project, Signal, SignalKind, SourceFile, SymbolKind};

/// Something that can be called, and with how many arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Callable {
    name: String,
    /// The type it is a member of.
    owner: Option<String>,
    takes: RangeInclusive<usize>,
    line: u32,
}

/// A callable of the base that no declaration of its file stands for now.
pub(super) struct Old<'a> {
    was: Callable,
    changed: &'a Changed<'a>,
    file: Option<FileId>,
    /// Where it is now, or its type.
    line: u32,
}

/// What a file says about the names that changed.
#[derive(Default)]
pub(super) struct Mentions {
    /// It says one of them, and may declare it too.
    says: bool,
    /// Its calls that fitted what was there, each with the position of what it calls.
    calls: Vec<(usize, Call)>,
}

/// The declarations that changed what they take.
pub(super) fn changed<'a>(changed: &'a [Changed<'a>]) -> Vec<Old<'a>> {
    changed.iter().flat_map(changed_calls).collect()
}

/// Every word that [`in_file`] asks for.
pub(super) fn names<'a>(old: &'a [Old<'_>]) -> impl Iterator<Item = &'a str> {
    old.iter()
        .flat_map(|old| [Some(&*old.was.name), old.was.owner.as_deref()])
        .flatten()
}

/// Looks for them in a file, given the words it says. Who was edited already saw the change: only
/// what it declares counts.
pub(super) fn in_file(
    project: &Project,
    file: &SourceFile,
    text: &str,
    said: &HashSet<&str>,
    old: &[Old<'_>],
    is_edited: bool,
) -> Mentions {
    let says = old.iter().any(|old| said.contains(&*old.was.name));
    if !says || is_edited {
        return Mentions {
            says,
            calls: Vec::new(),
        };
    }
    let imported = &project.imports.imports[file.id.0 as usize];
    let uses = |old: &Old<'_>| old.file.is_some_and(|old| imported.contains(&old));
    // Finding out what is code takes long: only where there may be a call.
    let may_call = |old: &Old<'_>| {
        let owner = old.was.owner.as_deref();
        said.contains(&*old.was.name)
            && owner.is_none_or(|owner| text.contains(owner))
            && (uses(old) || owner.is_some_and(|owner| said.contains(owner)))
    };
    let mut code = None;
    let mut calls = Vec::new();
    for (index, old) in old.iter().enumerate().filter(|(_, old)| may_call(old)) {
        let code = code.get_or_insert_with(|| Code::new(&project.languages, file.language, text));
        let owner = old.was.owner.as_deref();
        if owner.is_some_and(|owner| !code.code.contains(owner)) {
            continue;
        }
        let found = calls_of(code, &old.was.name, owner).into_iter();
        // One that names the type needs no other sign of being about it.
        let found = found.filter(|call| uses(old) || call.names_owner);
        let found = found.filter(|call| old.was.takes.contains(&call.count));
        calls.extend(found.map(|call| (index, call)));
    }
    Mentions { says, calls }
}

/// The ones that left calls behind. `read[i]` is about the file `i` of the project.
pub(super) fn left_behind(project: &Project, old: &[Old<'_>], read: &[Mentions]) -> Vec<Signal> {
    let called: BTreeSet<&str> = read
        .iter()
        .flat_map(|file| &file.calls)
        .map(|(index, _)| &*old[*index].was.name)
        .collect();
    if called.is_empty() {
        return Vec::new();
    }
    // It is rare to get here, so what is declared by those names now is only read here.
    let files = project.files.iter().zip(read);
    let files: Vec<&SourceFile> = files
        .filter(|(_, file)| file.says)
        .map(|(file, _)| file)
        .collect();
    let declared = imports::map_in_parallel(&files, |file| {
        let text = super::text(&project.root, &file.path);
        if !called.iter().any(|name| text.contains(name)) {
            return Vec::new();
        }
        let code = Code::new(&project.languages, file.language, &text);
        let mut declared = callables(&code, file.language);
        declared.retain(|it| called.contains(&*it.name));
        declared
    });
    let mut now: BTreeMap<&str, Vec<&Callable>> = BTreeMap::new();
    for it in declared.iter().flatten() {
        now.entry(&it.name).or_default().push(it);
    }
    let mut broken: BTreeMap<usize, Vec<(PathBuf, u32)>> = BTreeMap::new();
    for (file, found) in project.files.iter().zip(read) {
        for (index, call) in &found.calls {
            let was = &old[*index].was;
            let fits_now = now.get(was.name.as_str()).is_some_and(|all| {
                all.iter()
                    .filter(|it| !call.names_owner || it.owner == was.owner)
                    .any(|it| it.takes.contains(&call.count))
            });
            if !fits_now {
                let places = broken.entry(*index).or_default();
                places.push((file.path.clone(), call.line));
            }
        }
    }
    broken
        .into_iter()
        .map(|(index, also)| {
            let old = &old[index];
            let name = match &old.was.owner {
                Some(owner) => format!("{owner}.{}", old.was.name),
                None => old.was.name.clone(),
            };
            Signal {
                also,
                ..signal(
                    SignalKind::LeftBehind,
                    &old.changed.path,
                    Some(old.line),
                    name,
                )
            }
        })
        .collect()
}

fn changed_calls<'a>(changed: &'a Changed<'a>) -> Vec<Old<'a>> {
    // In JavaScript, a call with other arguments is not wrong.
    let is_loose = changed.rules.is_none_or(|rules| rules.loose_calls);
    let (Some(before), Some(now), false) = (&changed.before, &changed.now, is_loose) else {
        return Vec::new();
    };
    let now = callables(now, changed.language);
    callables(before, changed.language)
        .into_iter()
        .filter_map(|was| {
            let is_same = |it: &&Callable| it.name == was.name && it.owner == was.owner;
            let mut same = now.iter().filter(is_same).peekable();
            let line = match same.peek() {
                Some(it) => it.line,
                // It is gone. Without its type, who called it was about something else.
                None => match &was.owner {
                    Some(owner) => changed.now.iter().find_map(|code| {
                        let mut outline = code.source.outline.iter();
                        let owner = outline.find(|item| type_name(&item.name) == *owner);
                        owner.map(|owner| owner.line)
                    })?,
                    None => 1,
                },
            };
            let is_kept = same.any(|it| {
                it.takes.start() <= was.takes.start() && it.takes.end() >= was.takes.end()
            });
            (!is_kept).then_some(Old {
                was,
                changed,
                file: changed.file,
                line,
            })
        })
        .collect()
}

/// Every function and type with parameters that a file declares.
fn callables(code: &Code, language: Language) -> Vec<Callable> {
    let mut owners: Vec<&crate::source::Declaration> = Vec::new();
    let mut found = Vec::new();
    for item in &code.source.outline {
        owners.retain(|owner| owner.depth < item.depth);
        let mut around = owners.iter().rev();
        let owner = around.find(|owner| owner.kind != SymbolKind::Module);
        let owner = owner.map(|owner| type_name(&owner.name));
        owners.push(item);
        let is_function = matches!(item.kind, SymbolKind::Function | SymbolKind::Method);
        let is_type = matches!(item.kind, SymbolKind::Class | SymbolKind::Struct);
        if !is_function && !is_type {
            continue;
        }
        let line = code.start_of(item.line);
        let Some(at) = code.code[line..].find(&item.name) else {
            continue;
        };
        let Some(open) = parenthesis(&code.code, line + at + item.name.len()) else {
            continue;
        };
        let Some(parameters) = pieces(&code.code, open, true) else {
            continue;
        };
        found.push(Callable {
            name: item.name.clone(),
            owner,
            takes: takes(&parameters, language),
            line: item.line,
        });
    }
    found
}

/// How many arguments fit these parameters.
fn takes(parameters: &[&str], language: Language) -> RangeInclusive<usize> {
    let mut least = 0;
    let mut most = parameters.len();
    for (index, parameter) in parameters.iter().enumerate() {
        let parameter = parameter.trim();
        let starts = |words: &[&str]| words.iter().any(|word| parameter.starts_with(word));
        if language == Language::Rust && index == 0 {
            let name = parameter.split(':').next().unwrap_or_default();
            if name.split([' ', '&']).any(|word| word == "self") {
                // `it.run()` and `It::run(&it)`.
                continue;
            }
        }
        if starts(&["params ", "..."]) {
            most = usize::MAX;
        } else if !parameter.contains('=')
            && !starts(&["this "])
            && !parameter
                .split(':')
                .next()
                .is_some_and(|name| name.trim().ends_with('?'))
        {
            least += 1;
        }
    }
    least..=most
}

/// A call, as far as its text tells.
#[derive(Debug, PartialEq, Eq)]
struct Call {
    line: u32,
    /// How many arguments.
    count: usize,
    /// It says the type: `Cart.Total(1)` or `Cart::total(1)`.
    names_owner: bool,
}

/// The calls of `name`. The ones whose arguments cannot be counted are left out.
fn calls_of(code: &Code, name: &str, owner: Option<&str>) -> Vec<Call> {
    let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let text = &code.code;
    let mut found = Vec::new();
    for (at, _) in text.match_indices(name) {
        let end = at + name.len();
        if text[..at].ends_with(is_word) || text[end..].starts_with(is_word) {
            continue;
        }
        let line = code.line_of(at);
        let is_declared = code.source.outline.iter().any(|item| item.line == line);
        let Some(open) = parenthesis(text, end).filter(|_| !is_declared) else {
            continue;
        };
        let (plain, generic) = (pieces(text, open, false), pieces(text, open, true));
        // `a < b, c > d` is two arguments, or one.
        if let (Some(plain), Some(generic)) = (plain, generic)
            && plain.len() == generic.len()
            && !plain.iter().any(|piece| piece.contains('|'))
        {
            let before = text[..at].trim_end_matches([':', '.']);
            let start = owner.and_then(|owner| before.strip_suffix(owner));
            found.push(Call {
                line,
                count: plain.len(),
                names_owner: before.len() < at
                    && start.is_some_and(|start| !start.ends_with(is_word)),
            });
        }
    }
    found
}

/// The `(` that comes after a name, also past `<T>` or `::<T>`.
fn parenthesis(code: &str, after: usize) -> Option<usize> {
    let mut depth = 0_i32;
    for (at, letter) in code[after..].char_indices().take(300) {
        match letter {
            '(' if depth == 0 => return Some(after + at),
            '<' => depth += 1,
            '>' => depth -= 1,
            _ if depth > 0 || letter == ':' && code[after + at..].starts_with("::<") => {}
            ':' if code[after..after + at].ends_with(':') => {}
            _ => return None,
        }
    }
    None
}

/// What is between the commas of the parentheses that open at `open`. `None` if they do not
/// close.
fn pieces(code: &str, open: usize, has_types: bool) -> Option<Vec<&str>> {
    let mut depth = 0_i32;
    let mut start = open + 1;
    let mut found = Vec::new();
    let mut previous = ' ';
    for (at, letter) in code[open..].char_indices() {
        let at = open + at;
        match letter {
            '(' | '[' | '{' => depth += 1,
            '<' if has_types => depth += 1,
            '>' if has_types && !matches!(previous, '=' | '-') => depth -= 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 1 => {
                found.push(&code[start..at]);
                start = at + 1;
            }
            _ => {}
        }
        if depth == 0 {
            found.push(&code[start..at]);
            // Without any, and after a last comma.
            found.retain(|piece| !piece.trim().is_empty());
            return (letter == ')').then_some(found);
        }
        previous = letter;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Languages;

    fn code(text: &str) -> Code {
        Code::new(&Languages::default(), Language::Rust, text)
    }

    #[test]
    fn what_a_function_takes_is_counted() {
        let code = code(
            "fn a() {}\nfn b<T>(x: Map<u8, T>, y: (u8, u8),) {}\nimpl It {\n    fn c(&self, x: u8) {}\n}\n",
        );
        let found = callables(&code, Language::Rust);
        let found: Vec<_> = found.into_iter().map(|it| (it.name, it.takes)).collect();
        assert_eq!(
            found,
            [
                ("a".into(), 0..=0),
                ("b".into(), 2..=2),
                ("c".into(), 1..=2)
            ]
        );
    }

    #[test]
    fn optional_parameters_may_be_left_out() {
        let takes = |parameters: &[&str]| takes(parameters, Language::Added(0));
        assert_eq!(takes(&["int a", "int b = 1"]), 1..=2);
        assert_eq!(takes(&["this Cart cart", "int a"]), 1..=2);
        assert_eq!(takes(&["int a", "params int[] b"]), 1..=usize::MAX);
        assert_eq!(takes(&["a: number", "b?: number"]), 1..=2);
    }

    #[test]
    fn the_arguments_of_a_call_are_counted() {
        let code = code(
            "fn main() {\n    total(1, (2, 3));\n    // total(1);\n    total(a < b, c > d);\n    subtotal(1);\n    Cart::total(1, 2);\n}\n",
        );
        let call = |line, names_owner| Call {
            line,
            count: 2,
            names_owner,
        };
        assert_eq!(
            calls_of(&code, "total", Some("Cart")),
            [call(2, false), call(6, true)]
        );
    }
}
