//! The tests of a change, one by one: which are gone and which check less than before.

use std::collections::{BTreeSet, HashSet};
use std::ops::Range;
use std::path::Path;

use super::changed::{Changed, Code};
use super::signal;
use crate::model::{Pattern, ReviewRules, Signal, SignalKind};

/// How much of a test has to be the same, in percent, for it to be one that changed its name.
const SAME: usize = 50;

/// One test.
struct Test<'a> {
    path: &'a Path,
    name: &'a str,
    line: u32,
    /// Its lines that say something.
    lines: HashSet<&'a str>,
    /// The lines with a check.
    checks: Vec<&'a str>,
    /// How many of them say little.
    weak: usize,
}

/// The tests that are gone or that check less. What tested something that the change also took
/// away is not told.
pub(super) fn compare(changed: &[Changed<'_>]) -> Vec<Signal> {
    let mut before = Vec::new();
    let mut now = Vec::new();
    for file in changed {
        let Some(rules) = file.rules else { continue };
        before.extend(file.before.iter().flat_map(|it| all(&file.path, it, rules)));
        now.extend(file.now.iter().flat_map(|it| all(&file.path, it, rules)));
    }
    let gone_names = names_gone(changed);
    let mut found = Vec::new();
    let mut left: Vec<Option<Test<'_>>> = now.into_iter().map(Some).collect();
    // From the surest to the least sure way of being the same test.
    let ways: [fn(&Test<'_>, &Test<'_>) -> bool; 3] = [
        |old, new| old.name == new.name && old.path == new.path,
        |old, new| old.name == new.name && is_similar(old, new),
        is_similar,
    ];
    for is_same in ways {
        before.retain(|old| {
            let place = left
                .iter()
                .position(|new| new.as_ref().is_some_and(|new| is_same(old, new)));
            let Some(new) = place.and_then(|place| left[place].take()) else {
                return true;
            };
            found.extend(weaker(old, &new, &gone_names));
            false
        });
    }
    for old in before {
        if old.lines.iter().any(|line| says(line, &gone_names)) || says(old.name, &gone_names) {
            continue;
        }
        let mut files = changed.iter();
        let is_there = files.any(|file| file.path == old.path && file.now.is_some());
        found.push(signal(
            SignalKind::TestGone,
            old.path,
            // About where it was.
            is_there.then_some(old.line),
            old.name.to_owned(),
        ));
    }
    found
}

/// The lines, from 1, that are of some test.
pub(super) fn places(code: &Code, rules: &ReviewRules) -> Vec<Range<u32>> {
    found(code, rules)
        .map(|(_, body)| code.line_of(body.start)..code.line_of(body.end) + 1)
        .collect()
}

/// The name of each test and where all of it is.
fn found<'a>(
    code: &'a Code,
    rules: &'a ReviewRules,
) -> impl Iterator<Item = (&'a str, Range<usize>)> {
    let matches = rules
        .test
        .iter()
        .flat_map(|test| test.regex().captures_iter(&code.code));
    matches.filter_map(|captures| {
        let (name, whole) = (captures.name("name")?, captures.get(0)?);
        // The name may be a string, which is blank there.
        let text = code.text.get(name.range())?;
        let text = text.trim().trim_matches(['"', '\'', '`']);
        Some((text, whole.start()..end_of(&code.code, whole.end())))
    })
}

/// Where a test ends, from inside its first `(`: at the `)` of a call, or after the block of a
/// function.
fn end_of(code: &str, from: usize) -> usize {
    let mut depth = 1_i32;
    let mut has_result = false;
    let bytes = code.as_bytes();
    for (at, &byte) in bytes.iter().enumerate().skip(from) {
        match byte {
            b'(' if depth == 0 && !has_result => return at,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth < 0 || depth == 0 && byte == b'}' {
                    return at + 1;
                }
            }
            b';' if depth == 0 => return at + 1,
            // `-> Result<(), Error> {` and `=> Assert.True(it);`
            b'>' if depth == 0 && matches!(bytes[at - 1], b'-' | b'=') => has_result = true,
            _ => {}
        }
    }
    code.len()
}

fn all<'a>(path: &'a Path, code: &'a Code, rules: &'a ReviewRules) -> Vec<Test<'a>> {
    let count = |pattern: &Option<Pattern>, body: &str| {
        let pattern = pattern.as_ref();
        pattern.map_or(0, |pattern| pattern.regex().find_iter(body).count())
    };
    found(code, rules)
        .map(|(name, body)| {
            let (first, last) = (code.line_of(body.start), code.line_of(body.end - 1));
            let lines = (first..=last).filter_map(|line| code.source.lines.get(line as usize - 1));
            let checks = rules
                .check
                .iter()
                .flat_map(|check| check.regex().find_iter(&code.code[body.clone()]));
            Test {
                path,
                name,
                line: first,
                lines: lines
                    .map(|line| line.trim())
                    .filter(|line| line.chars().any(char::is_alphanumeric))
                    .collect(),
                checks: checks
                    .filter_map(|check| {
                        let line = code.line_of(body.start + check.start());
                        Some(code.source.lines.get(line as usize - 1)?.trim())
                    })
                    .collect(),
                weak: count(&rules.weak_check, &code.code[body]),
            }
        })
        .collect()
}

fn is_similar(old: &Test<'_>, new: &Test<'_>) -> bool {
    let same = old.lines.intersection(&new.lines).count();
    let most = old.lines.len().max(new.lines.len()).max(1);
    same * 100 / most >= SAME
}

fn weaker(old: &Test<'_>, new: &Test<'_>, gone_names: &HashSet<&str>) -> Option<Signal> {
    // A check of what does not exist any more could not stay.
    let lost = old
        .checks
        .iter()
        .filter(|check| !new.checks.contains(check) && says(check, gone_names));
    let before = old.checks.len() - lost.count();
    let now = new.checks.len();
    if now < before {
        let text = format!("{}: {before} before, {now} now", new.name);
        return Some(signal(
            SignalKind::FewerChecks,
            new.path,
            Some(new.line),
            text,
        ));
    }
    // As many checks, but more of them say little.
    (new.weak > old.weak && now - new.weak < before.saturating_sub(old.weak)).then(|| {
        signal(
            SignalKind::WeakerChecks,
            new.path,
            Some(new.line),
            new.name.to_owned(),
        )
    })
}

/// What was declared outside of tests and is not declared in any changed file now.
fn names_gone<'a>(changed: &'a [Changed<'_>]) -> HashSet<&'a str> {
    let names = |code: &'a Option<Code>| {
        let outline = code.iter().flat_map(|code| &code.source.outline);
        outline.map(|item| item.name.as_str())
    };
    let now: BTreeSet<&str> = changed.iter().flat_map(|file| names(&file.now)).collect();
    changed
        .iter()
        .filter(|file| !file.is_test)
        .flat_map(|file| names(&file.before))
        .filter(|name| name.len() > 2 && !now.contains(name))
        .collect()
}

/// Whether a text has one of the words, also as a part of a name such as `Total_is_right`.
fn says(text: &str, words: &HashSet<&str>) -> bool {
    text.split(|letter: char| !letter.is_alphanumeric() && letter != '_')
        .chain(text.split(|letter: char| !letter.is_alphanumeric()))
        .any(|word| words.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages;
    use crate::model::{Language, Languages};

    fn told(before: &str, now: &str, language: Language) -> Vec<(SignalKind, String)> {
        let languages = Languages::default();
        let code = |text| Code::new(&languages, language, text);
        let changed = [Changed {
            path: "tests/a".into(),
            file: None,
            language,
            rules: languages::review_rules(&languages, language),
            is_test: true,
            before: Some(code(before)),
            now: Some(code(now)),
            new_lines: BTreeSet::new(),
            touched: BTreeSet::new(),
        }];
        let found = compare(&changed).into_iter();
        found.map(|signal| (signal.kind, signal.text)).collect()
    }

    #[test]
    fn a_test_that_is_gone_is_told_by_its_name() {
        let two = "#[test]\nfn adds() {\n    assert_eq!(add(1), 2);\n}\n\n#[test]\nfn takes() -> Result<(), ()> {\n    let left = take(9);\n    assert_eq!(left, 8);\n    Ok(())\n}\n";
        let one = "#[test]\nfn adds() {\n    assert_eq!(add(1), 2);\n}\n";
        assert_eq!(
            told(two, one, Language::Rust),
            [(SignalKind::TestGone, "takes".into())]
        );
        assert_eq!(told(one, two, Language::Rust), []);
        // Another name for the same test.
        let renamed = two.replace("fn takes", "fn takes_one");
        assert_eq!(told(two, &renamed, Language::Rust), []);
    }

    #[test]
    fn a_test_that_checks_less_is_told() {
        let before = "it('sums', async () => {\n  const it = await sum();\n  expect(it).toBe(3);\n  expect(sum(2)).toBe(4);\n});\n";
        let fewer = "it('sums', async () => {\n  const it = await sum();\n  // expect(it).toBe(3);\n  expect(sum(2)).toBe(4);\n});\n";
        assert_eq!(
            told(before, fewer, Language::TypeScript),
            [(SignalKind::FewerChecks, "sums: 2 before, 1 now".into())]
        );
        let weaker = before.replace("expect(it).toBe(3)", "expect(it).toBeDefined()");
        assert_eq!(
            told(before, &weaker, Language::TypeScript),
            [(SignalKind::WeakerChecks, "sums".into())]
        );
    }
}
