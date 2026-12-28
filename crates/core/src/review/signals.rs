//! What a person should look at before anything else: what is often wrong in code written in a
//! hurry, by people or by assistants. Each one needs evidence in the code: a clue that is
//! wrong half of the time teaches to ignore all of them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::changed::{Changed, Code};
use super::order::is_test;
use super::{Changes, calls, checks, dependencies, name_of, signal};
use crate::git::{PatchKind, PatchLine};
use crate::model::{Duplicate, FileId, Pattern, Project, Review, Signal, SignalKind};
use crate::query;

/// How many of one kind are told in one file.
const PER_FILE: usize = 3;

/// The first and the last line of something, from 1.
type Place = (u32, u32);

/// Everything that asks for a look, the most serious first.
pub(super) fn find(
    project: &Project,
    changes: &Changes,
    changed: &[Changed<'_>],
    review: &Review,
) -> Vec<Signal> {
    let skipped: BTreeSet<&Path> = review.skipped.iter().map(|(path, _)| &**path).collect();
    let mut found = of_lines(&changes.lines, &skipped);
    found.extend(dependencies::new(
        &project.root,
        &review.since,
        &changes.lines,
    ));
    // Without rules for its language, only the name tells that a file has tests.
    let untold = changes.deleted.iter().filter(|path| {
        let mut files = changed.iter().filter(|file| file.path == **path);
        is_test(path)
            && !skipped.contains(path.as_path())
            && is_code(path)
            && files.all(|file| file.rules.is_none())
    });
    let kind = SignalKind::TestDeleted;
    found.extend(untold.map(|path| signal(kind, path, None, String::new())));
    found.extend(changed.iter().flat_map(of_code));
    found.extend(checks::compare(changed));
    found.extend(calls::left_behind(project, changed));
    found.extend(of_structure(project, review));
    let copies = review.duplicates.iter();
    found.extend(copies.filter_map(|copy| of_copy(project, copy)));
    found.sort_by(|a, b| (a.kind, &a.path, a.line).cmp(&(b.kind, &b.path, b.line)));
    found
}

fn of_structure(project: &Project, review: &Review) -> Vec<Signal> {
    let path = |file: FileId| &*project.files[file.0 as usize].path;
    // Where files see each other by package, the ones of a module need each other all the time.
    let is_usual = |cycle: &[FileId]| {
        let Some((&first, others)) = cycle.split_first() else {
            return true;
        };
        let language = project.files[first.0 as usize].language;
        let description = project.languages.description(language);
        let module = query::module_of(project, first);
        description.is_some_and(|it| it.package.is_some())
            && others
                .iter()
                .all(|&file| query::module_of(project, file) == module)
    };
    let cycles = review.new_cycles.iter().filter(|cycle| !is_usual(cycle));
    let cycles = cycles.filter_map(|cycle| {
        let names = cycle.iter().map(|&file| crate::paths::slashed(path(file)));
        let names: Vec<String> = names.collect();
        let first = path(*cycle.first()?);
        Some(signal(SignalKind::Cycle, first, None, names.join(", ")))
    });
    let forbidden = review.new_violations.iter().map(|broken| {
        let to = crate::paths::slashed(path(broken.to));
        let text = match &broken.because {
            Some(because) => format!("{to}: {because}"),
            None => to,
        };
        signal(SignalKind::ForbiddenImport, path(broken.from), None, text)
    });
    cycles.chain(forbidden).collect()
}

fn of_copy(project: &Project, copy: &Duplicate) -> Option<Signal> {
    let path = |file: FileId| &project.files[file.0 as usize].path;
    let name = copy.function.clone()?;
    Some(Signal {
        also: vec![(path(copy.other).clone(), copy.other_line)],
        ..signal(SignalKind::Copied, path(copy.file), Some(copy.line), name)
    })
}

/// What any file tells, of code or not.
fn of_lines(lines: &[PatchLine], skipped: &BTreeSet<&Path>) -> Vec<Signal> {
    let mut found: Vec<Signal> = Vec::new();
    let mut path = PathBuf::new();
    let mut removed = BTreeSet::new();
    for line in lines {
        match line.kind {
            PatchKind::File => {
                path = PathBuf::from(&line.text);
                removed.clear();
                if is_pipeline(&path) {
                    let kind = SignalKind::Pipeline;
                    found.push(signal(kind, &path, None, String::new()));
                }
            }
            PatchKind::Removed => {
                removed.insert(line.text.trim());
            }
            // A line that only moved, or changed its indentation, brings nothing.
            PatchKind::Added
                if !removed.contains(line.text.trim())
                    && !skipped.contains(path.as_path())
                    && is_secret(&path, &line.text) =>
            {
                let same = found
                    .iter()
                    .filter(|it| it.kind == SignalKind::Secret && it.path == path);
                if same.count() < PER_FILE {
                    // The secret itself is not repeated in what is printed.
                    let kind = SignalKind::Secret;
                    found.push(signal(kind, &path, line.number, String::new()));
                }
            }
            _ => {}
        }
    }
    found
}

/// What the new lines of a file of code tell.
fn of_code(file: &Changed<'_>) -> Vec<Signal> {
    let Some(now) = file.now.as_ref().filter(|_| is_code(&file.path)) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut add = |kind, places: fn(&Code) -> Vec<Place>| {
        let places = brought(file, places(now), file.before.as_ref().map(places));
        found.extend(tell(file, now, kind, &places));
    };
    add(SignalKind::TestSkipped, |code| lines_with(code, skips));
    if !file.is_test {
        add(SignalKind::CheckSilenced, |code| lines_with(code, silences));
    }
    add(SignalKind::LeftToDo, |code| lines_with(code, is_left));
    let Some(rules) = file.rules else {
        return found;
    };
    let tests = checks::places(now, rules);
    // In Rust they are at the end of the file they test.
    let first_test = now.code.find("#[cfg(test)]").map(|at| now.line_of(at));
    let in_test = |line: &u32| {
        file.is_test
            || first_test.is_some_and(|first| *line > first)
            || tests.iter().any(|test| test.contains(line))
    };
    let dropped = |code: &Code| match &rules.dropped_error {
        Some(pattern) => dropped(code, pattern, rules.harmless_error.as_ref()),
        None => Vec::new(),
    };
    let unwritten = |code: &Code| {
        let found = rules.unwritten.iter();
        let found = found.flat_map(|it| it.regex().find_iter(&code.code));
        let found = found.map(|it| code.line_of(it.start()));
        found.map(|line| (line, line)).collect()
    };
    for (kind, now_at, before) in [
        (
            SignalKind::ErrorSwallowed,
            dropped(now),
            file.before.as_ref().map(dropped),
        ),
        (
            SignalKind::Unwritten,
            unwritten(now),
            file.before.as_ref().map(unwritten),
        ),
    ] {
        let mut places = brought(file, now_at, before);
        places.retain(|line| !in_test(line));
        found.extend(tell(file, now, kind, &places));
    }
    found
}

/// Of the places of now, the ones that the change brought: where it touched, and no more than
/// there are more of than before. Each is told by its first line.
fn brought(file: &Changed<'_>, now: Vec<Place>, before: Option<Vec<Place>>) -> Vec<u32> {
    let more = now.len().saturating_sub(before.map_or(0, |it| it.len()));
    let is_new =
        |&(first, last): &Place| file.touched.range(first..=last.max(first)).next().is_some();
    let new = now.into_iter().filter(is_new).take(more);
    new.map(|(first, _)| first).collect()
}

fn tell(file: &Changed<'_>, now: &Code, kind: SignalKind, places: &[u32]) -> Vec<Signal> {
    let places = places.iter().take(PER_FILE);
    places
        .map(|&line| {
            let text = now.source.lines.get(line as usize - 1);
            let text = text.map_or("", |text| text.trim());
            let text = text.chars().take(80).collect();
            signal(kind, &file.path, Some(line), text)
        })
        .collect()
}

/// The lines that `test` accepts, given their code and their comments.
fn lines_with(code: &Code, test: fn(&str, &str) -> bool) -> Vec<Place> {
    let lines = code.code.lines().zip(code.comments.lines()).zip(1..);
    lines
        .filter(|((code, comment), _)| test(code.trim(), comment.trim()))
        .map(|(_, line)| (line, line))
        .collect()
}

/// The errors that are dropped without saying why.
fn dropped(code: &Code, pattern: &Pattern, harmless: Option<&Pattern>) -> Vec<Place> {
    let found = pattern.regex().find_iter(&code.code);
    found
        .filter(|it| !harmless.is_some_and(|harmless| harmless.regex().is_match(it.as_str())))
        .map(|it| {
            let start = it.start() + it.as_str().len() - it.as_str().trim_start().len();
            (code.line_of(start), code.line_of(it.end() - 1))
        })
        .filter(|&(first, last)| !code.is_explained(first, last))
        .collect()
}

fn skips(code: &str, _: &str) -> bool {
    let starts = |signs: &[&str]| signs.iter().any(|sign| code.starts_with(sign));
    let has = |signs: &[&str]| signs.iter().any(|sign| code.contains(sign));
    starts(&[
        "#[ignore",
        "[Ignore]",
        "[Ignore(",
        "@Disabled",
        "@Ignore",
        "@pytest.mark.skip",
        "xit(",
        "xdescribe(",
    ]) || code.starts_with('[') && has(&["Skip =", "Skip="])
        || has(&["it.skip(", "test.skip(", "describe.skip(", "t.Skip("])
}

fn silences(code: &str, comment: &str) -> bool {
    let in_code = [
        "#[allow(",
        "#![allow(",
        "#pragma warning disable",
        "[SuppressMessage",
        "[assembly: SuppressMessage",
        "@SuppressWarnings",
    ];
    let in_comment = [
        "eslint-disable",
        "@ts-ignore",
        "@ts-nocheck",
        "noqa",
        "type: ignore",
        "phpstan-ignore",
        "rubocop:disable",
        "nolint",
    ];
    // Saying why is what a reviewer would ask for.
    let is_explained = code.contains("reason =")
        || code.contains("Justification")
        || comment.contains(" -- ")
        || !comment.is_empty() && in_code.iter().any(|sign| code.starts_with(sign));
    !is_explained
        && (in_code.iter().any(|sign| code.starts_with(sign))
            || in_comment.iter().any(|sign| comment.contains(sign)))
}

fn is_left(_: &str, comment: &str) -> bool {
    // `TODO` alone is also a word: "all", in Portuguese and Spanish.
    static LEFT: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"\b(?:TODO|FIXME|HACK)\s*[:(]|\bFIXME\b").ok());
    LEFT.as_ref().is_some_and(|left| left.is_match(comment))
}

fn is_pipeline(path: &Path) -> bool {
    let name = name_of(path);
    path.starts_with(".github/workflows")
        || path.starts_with(".github/actions")
        || matches!(
            name.as_str(),
            "Dockerfile" | ".gitlab-ci.yml" | "azure-pipelines.yml" | "Jenkinsfile"
        )
}

/// Whether the name is of a file of code, also of a language that nobody described.
pub(super) fn is_code(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    matches!(
        &*extension,
        "rs" | "cs"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "vue"
            | "py"
            | "go"
            | "java"
            | "kt"
            | "php"
            | "rb"
            | "swift"
            | "c"
            | "cpp"
            | "h"
    )
}

/// The shape of a known key; or, outside of tests, a name that says it is secret with a value
/// that looks like one.
fn is_secret(path: &Path, text: &str) -> bool {
    static KEYS: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let keys = [
            r"-----BEGIN (?:[A-Z]+ )*PRIVATE KEY-----\s*$",
            r"\bAKIA[0-9A-Z]{16}\b",
            r"\bgh[pousr]_[A-Za-z0-9]{36}",
            r"\bsk-ant-[A-Za-z0-9_-]{20}",
            r"\bxox[abp]-[0-9A-Za-z-]{20}",
        ];
        Regex::new(&keys.join("|")).ok()
    });
    static NAMED: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let name = r"(?i)(?:password|passwd|secret|api_?key|token|pwd)\w*";
        Regex::new(&format!(r#"{name}["']?\s*(?:=|:|=>)\s*["']([^"']+)["']"#)).ok()
    });
    if KEYS.as_ref().is_some_and(|keys| keys.is_match(text)) {
        return true;
    }
    if is_test(path) {
        return false;
    }
    let named = NAMED.as_ref().and_then(|named| named.captures(text));
    named.and_then(|it| it.get(1)).is_some_and(|value| {
        let value = value.as_str();
        let lower = value.to_lowercase();
        let is_example = ["example", "sample", "changeme", "your", "dummy", "xxx"]
            .iter()
            .any(|word| lower.contains(word));
        value.len() >= 8
            && !is_example
            && !value.contains([' ', '{', '$', '<', '*', '.', '/', '(', ':', ','])
            && value.chars().any(|letter| letter.is_ascii_digit())
            && value.chars().any(char::is_alphabetic)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages;
    use crate::model::{Language, Languages};

    /// What is told of a file where every line is new.
    fn told(language: Language, path: &str, text: &str) -> Vec<(SignalKind, Option<u32>)> {
        let languages = Languages::default();
        let file = Changed {
            path: path.into(),
            file: None,
            language,
            rules: languages::review_rules(&languages, language),
            is_test: is_test(Path::new(path)),
            before: None,
            now: Some(Code::new(&languages, language, text)),
            new_lines: BTreeSet::new(),
            touched: (1..=text.lines().count() as u32).collect(),
        };
        let found = of_code(&file).into_iter();
        found.map(|signal| (signal.kind, signal.line)).collect()
    }

    #[test]
    fn what_is_wrong_is_told_with_its_line() {
        use SignalKind::*;
        let rust = "#[allow(dead_code)]\nfn a() {\n    // TODO: finish\n    let _ = save();\n    todo!()\n}\n";
        assert_eq!(
            told(Language::Rust, "a.rs", rust),
            [
                (CheckSilenced, Some(1)),
                (LeftToDo, Some(3)),
                (Unwritten, Some(5)),
            ],
            "the comment above says why the error is dropped"
        );
        let rust = "fn a() {\n    let _ = save();\n}\n";
        assert_eq!(
            told(Language::Rust, "a.rs", rust),
            [(ErrorSwallowed, Some(2))]
        );
        let script =
            "try {\n  save();\n} catch (error) {\n}\n// @ts-ignore\nit.skip('a', () => {});\n";
        assert_eq!(
            told(Language::TypeScript, "a.ts", script),
            [
                (TestSkipped, Some(6)),
                (CheckSilenced, Some(5)),
                (ErrorSwallowed, Some(3)),
            ]
        );
    }

    #[test]
    fn what_only_looks_wrong_is_not_told() {
        let rust = "fn a() {\n    let signs = [\"#[ignore\", \"TODO: x\", \"todo!()\"];\n    // TODO o texto\n    let _ = writeln!(text);\n    // Nobody is listening.\n    let _ = save();\n}\n";
        assert_eq!(told(Language::Rust, "a.rs", rust), []);
        let rust = "#[test]\nfn a() {\n    let _ = save();\n}\n";
        assert_eq!(told(Language::Rust, "a.rs", rust), []);
        let script = "try {\n  save();\n} catch {\n  // The next one tries again.\n}\n// eslint-disable-next-line no-new -- it registers itself\n";
        assert_eq!(told(Language::TypeScript, "a.ts", script), []);
    }

    #[test]
    fn secrets_are_known_by_their_shape() {
        let is_secret = |path: &str, text: &str| is_secret(Path::new(path), text);
        let key = format!("key: AKIA{}", "ABCDEFGH12345678");
        assert!(is_secret("a.yml", &key));
        assert!(is_secret("a.cs", "var password = \"hunter2hunter2\";"));
        for line in [
            "let token = next_token();",
            "var password = config[\"Password\"];",
            "const tokenName = 'access.token';",
            "\"password\": \"your-password-1\"",
            "if text.contains(\"AKIA\") {",
        ] {
            assert!(!is_secret("a.cs", line), "{line}");
        }
        assert!(!is_secret(
            "tests/a.cs",
            "var password = \"hunter2hunter2\";"
        ));
    }
}
