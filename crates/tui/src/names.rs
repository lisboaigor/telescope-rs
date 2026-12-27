//! Names of modules, folders, files and symbols, as the screen shows them.

use std::path::Path;

use telescope_rs_core::model::{
    Commit, FileId, FolderId, Language, Languages, ModuleId, Project, Relations, SymbolKind,
    SymbolTarget,
};
use telescope_rs_core::query;

use crate::board::{self, Board, Item};
use crate::files;

/// Short name of a module: without the project name in front, which packages of the
/// same project usually repeat. `shop-core` in the project `shop` is `core`.
#[must_use]
pub fn module(project: &Project, module: ModuleId) -> &str {
    let name = project.modules[module.0 as usize].name.as_str();
    name.strip_prefix(project.name.as_str())
        .and_then(|rest| rest.strip_prefix(['-', '_', '/']))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(name)
}

/// Name of a folder, with `/` at the end.
#[must_use]
pub fn folder(project: &Project, folder: FolderId) -> String {
    match project.folders[folder.0 as usize].path.file_name() {
        Some(name) => format!("{}/", name.to_string_lossy()),
        None => "./".into(),
    }
}

/// Name of a file, without the path.
#[must_use]
pub fn file(project: &Project, file: FileId) -> String {
    let path = &project.files[file.0 as usize].path;
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Name of a box, without decoration.
#[must_use]
pub fn item(project: &Project, item: Item) -> String {
    match item {
        Item::Module(id) => module(project, id).to_owned(),
        Item::Folder(id) => folder(project, id),
        Item::File(id) => file(project, id),
    }
}

/// Title of a box: the name and, for a module in a cycle, `⇄`.
#[must_use]
pub fn title(project: &Project, item: Item) -> String {
    let name = self::item(project, item);
    match item {
        Item::Module(module) if board::in_cycle(project, module) => format!("{name} ⇄"),
        _ => name,
    }
}

/// Title of a box, which may stand for a group: `12 modules`.
#[must_use]
pub fn card(project: &Project, board: &Board, item: Item) -> String {
    match board.groups.get(&item) {
        Some(group) => self::group(group),
        None => title(project, item),
    }
}

/// How many items there are in a group, and of what.
#[must_use]
pub fn group(items: &[Item]) -> String {
    let all = |test: fn(&Item) -> bool| items.iter().all(test);
    let word = if all(|item| matches!(item, Item::Module(_))) {
        "module"
    } else if all(|item| matches!(item, Item::Folder(_))) {
        "folder"
    } else if all(|item| matches!(item, Item::File(_))) {
        "file"
    } else {
        "part"
    };
    count(items.len(), word)
}

/// Folder as seen from its module: `module/inner/folder`.
#[must_use]
pub fn place(project: &Project, folder: FolderId) -> String {
    let data = &project.folders[folder.0 as usize];
    let root = &project.folders[project.modules[data.module.0 as usize].root.0 as usize];
    let inner = data.path.strip_prefix(&root.path).unwrap_or(&data.path);
    let module = module(project, data.module);
    match inner {
        inner if inner == Path::new("") => module.to_owned(),
        inner => format!("{module}/{}", inner.display()),
    }
}

/// Where `file` is, seen from `from`: `same folder`, the folder, if the module is the
/// same, or the module and the folder.
#[must_use]
pub fn relative_place(project: &Project, from: FileId, file: FileId) -> String {
    let folder = |file: FileId| project.files[file.0 as usize].folder;
    if folder(from) == folder(file) {
        return "same folder".into();
    }
    let place = place(project, folder(file));
    if files::module_of(project, from) == files::module_of(project, file) {
        match place.split_once('/') {
            Some((_, inner)) => format!("{inner}/"),
            None => "module root".into(),
        }
    } else {
        place
    }
}

/// Path of `file` seen from `from`: `./name` in the same folder.
#[must_use]
pub fn relative_path(project: &Project, from: FileId, file: FileId) -> String {
    let (from, to) = (
        &project.files[from.0 as usize],
        &project.files[file.0 as usize],
    );
    if from.folder == to.folder {
        format!("./{}", self::file(project, file))
    } else {
        to.path.display().to_string()
    }
}

/// Name of a search result.
#[must_use]
pub fn hit(project: &Project, hit: query::Hit) -> String {
    match hit {
        query::Hit::Module(id) => module(project, id).to_owned(),
        query::Hit::Folder(id) => {
            format!("{}/", project.folders[id.0 as usize].path.display())
        }
        query::Hit::File(id) => project.files[id.0 as usize].path.display().to_string(),
    }
}

/// Word of the language for a classification.
#[must_use]
pub fn kind(languages: &Languages, kind: SymbolKind, language: Language) -> &str {
    let own = languages.description(language);
    if let Some(word) = own.and_then(|own| own.words.get(&kind)) {
        return word;
    }
    match kind {
        SymbolKind::Module => match language {
            Language::Rust => "mod",
            Language::TypeScript | Language::Tsx => "namespace",
            _ => "module",
        },
        SymbolKind::Struct => "struct",
        SymbolKind::Class => "class",
        SymbolKind::Enum => "enum",
        SymbolKind::Variant => "variant",
        SymbolKind::Interface => match language {
            Language::Rust => "trait",
            _ => "interface",
        },
        SymbolKind::Impl => "impl",
        SymbolKind::TypeAlias => "type",
        SymbolKind::Function => "function",
        SymbolKind::Method => "method",
        SymbolKind::Field => "field",
        SymbolKind::Constant => "const",
        SymbolKind::Other => "symbol",
    }
}

/// Name of a symbol: `add()` for what can be called. An `impl` block shows only what is
/// not already in its classification.
#[must_use]
pub fn symbol(name: &str, kind: SymbolKind) -> String {
    match kind {
        SymbolKind::Function | SymbolKind::Method => format!("{name}()"),
        SymbolKind::Impl => match query::impl_parts(name) {
            (Some(of_trait), target) => format!("{of_trait} for {target}"),
            (None, target) => target.to_owned(),
        },
        _ => name.to_owned(),
    }
}

/// A symbol inside another one: the classification comes before the name.
#[must_use]
pub fn member(languages: &Languages, name: &str, kind: SymbolKind, language: Language) -> String {
    let word = self::kind(languages, kind, language);
    match (kind, query::impl_parts(name)) {
        // Inside the type, saying which type it is for would only repeat it.
        (SymbolKind::Impl, (Some(of_trait), _)) => format!("{word} {of_trait}"),
        _ => format!("{word} {}", symbol(name, kind)),
    }
}

/// Headings of both sides of a symbol, which depend on what it is. The second is empty
/// when there is only one side.
#[must_use]
pub const fn sides(relations: &Relations) -> [&'static str; 2] {
    match relations {
        Relations::Calls { .. } => ["▲ Called by", "▼ Calls"],
        Relations::Implementations(_) => ["▲ Implemented by", ""],
        Relations::References(_) => ["▲ Used at", ""],
        Relations::Mentions(_) => ["≈ Named at", ""],
    }
}

/// The other side of a link: `add() · cart.rs`, or `cart.rs:12 let cart = …`.
#[must_use]
pub fn target(target: &SymbolTarget, relations: &Relations) -> String {
    let path = &target.location.path;
    let file = path.file_name().unwrap_or(path.as_os_str()).display();
    let label = &target.label;
    match relations {
        Relations::Calls { .. } => format!("{label}() · {file}"),
        _ => format!("{file}:{} {label}", target.location.line),
    }
}

/// How long before `now` something was, in the largest unit that fits: `3 days ago`.
#[must_use]
pub fn ago(now: i64, time: i64) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    let past = now - time;
    let units = [
        (365 * DAY, "year"),
        (30 * DAY, "month"),
        (DAY, "day"),
        (HOUR, "hour"),
        (MINUTE, "minute"),
    ];
    match units.into_iter().find(|&(length, _)| past >= length) {
        Some((length, unit)) => {
            let number = usize::try_from(past / length).unwrap_or_default();
            format!("{} ago", count(number, unit))
        }
        None => "just now".into(),
    }
}

/// `Ana, 3 days ago`.
#[must_use]
pub fn signature(commit: &Commit, now: i64) -> String {
    format!("{}, {}", commit.author, ago(now, commit.time))
}

/// Name of a branch or tag, or the beginning of a hash: enough to tell it from the others.
#[must_use]
pub fn reference(name: &str) -> &str {
    let is_hash = name.len() == 40 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
    if is_hash { &name[..8] } else { name }
}

/// `1 person`, `3 people`.
#[must_use]
pub fn people(number: usize) -> String {
    match number {
        1 => "1 person".into(),
        number => format!("{} people", grouped(number)),
    }
}

/// How many of `times` there are in each part of the period they span, from the oldest.
#[must_use]
pub fn sparkline(times: &[i64]) -> String {
    const PARTS: i64 = 20;
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let (Some(&first), Some(&last)) = (times.iter().min(), times.iter().max()) else {
        return String::new();
    };
    let span = (last - first).max(1);
    let mut counts = [0_usize; PARTS as usize];
    for time in times {
        let part = ((time - first) * PARTS / span).clamp(0, PARTS - 1);
        counts[usize::try_from(part).unwrap_or(0)] += 1;
    }
    let most = counts.iter().max().copied().unwrap_or(1).max(1);
    let bar = |count: usize| match count {
        0 => ' ',
        count => BARS[(count * BARS.len()).div_ceil(most) - 1],
    };
    counts.into_iter().map(bar).collect()
}

/// `Ana 12, Bia 3 and 2 more`.
#[must_use]
pub fn authors(authors: &[(&str, usize)]) -> String {
    let named: Vec<_> = authors
        .iter()
        .take(3)
        .map(|(name, commits)| format!("{name} {commits}"))
        .collect();
    match authors.len() - named.len() {
        0 => named.join(", "),
        more => format!("{} and {more} more", named.join(", ")),
    }
}

/// `1 file`, `2,332 files`.
#[must_use]
pub fn count(number: usize, noun: &str) -> String {
    let plural = if number == 1 { "" } else { "s" };
    format!("{} {noun}{plural}", grouped(number))
}

/// Number with a comma every three digits.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_have_plural_and_separators() {
        assert_eq!(count(1, "file"), "1 file");
        assert_eq!(count(0, "file"), "0 files");
        assert_eq!(count(999, "file"), "999 files");
        assert_eq!(count(1_234_567, "file"), "1,234,567 files");
    }

    #[test]
    fn times_use_the_largest_unit() {
        let day = 24 * 60 * 60;
        for (past, expected) in [
            (-5, "just now"),
            (59, "just now"),
            (60, "1 minute ago"),
            (2 * 60 * 60 + 5, "2 hours ago"),
            (29 * day, "29 days ago"),
            (60 * day, "2 months ago"),
            (800 * day, "2 years ago"),
        ] {
            assert_eq!(ago(1_000_000_000, 1_000_000_000 - past), expected);
        }
        let many = [("Ana", 9), ("Bia", 4), ("Caio", 2), ("Davi", 1)];
        assert_eq!(authors(&many), "Ana 9, Bia 4, Caio 2 and 1 more");
        assert_eq!(authors(&many[..1]), "Ana 9");
        assert_eq!(sparkline(&[0, 100, 100]), format!("▄{}█", " ".repeat(18)));
        assert_eq!(sparkline(&[7]).trim(), "█");
    }

    #[test]
    fn members_say_what_they_are_before_the_name() {
        let rust = Language::Rust;
        for (name, kind, expected) in [
            ("add", SymbolKind::Method, "method add()"),
            ("items", SymbolKind::Field, "field items"),
            (
                "impl fmt::Display for Cart<T>",
                SymbolKind::Impl,
                "impl Display",
            ),
        ] {
            assert_eq!(member(&Languages::default(), name, kind, rust), expected);
        }
    }
}
