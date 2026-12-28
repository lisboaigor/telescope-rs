//! In which order to read the changed files, and which of them have no test.

use std::collections::{BTreeSet, VecDeque};
use std::path::Path;

use crate::model::{FileId, Language, Project, Step, SymbolKind};
use crate::{layers, source};

/// What is used comes before who uses it, also through files that did not change. The tests are
/// the last ones.
#[must_use]
pub fn steps(project: &Project, files: &[FileId]) -> Vec<Step> {
    let changed: BTreeSet<FileId> = files.iter().copied().collect();
    let uses: Vec<Vec<usize>> = files
        .iter()
        .map(|&file| {
            let reached = reached(project, file);
            let others = changed
                .intersection(&reached)
                .filter(|&&other| other != file);
            others
                .filter_map(|other| files.binary_search(other).ok())
                .collect()
        })
        .collect();
    // The first layer is what nobody uses: reading goes from the last one.
    let (layers, _) = layers::order(&uses);
    let mut ordered: Vec<FileId> = layers
        .into_iter()
        .rev()
        .flatten()
        .map(|index| files[index])
        .collect();
    ordered.sort_by_key(|&file| is_test(&project.files[file.0 as usize].path));
    ordered
        .into_iter()
        .map(|file| Step {
            file,
            stamp: stamp(&project.root.join(&project.files[file.0 as usize].path)),
        })
        .collect()
}

/// Everything that `file` imports, directly or not.
fn reached(project: &Project, file: FileId) -> BTreeSet<FileId> {
    let mut reached = BTreeSet::new();
    let mut pending = VecDeque::from([file]);
    while let Some(next) = pending.pop_front() {
        let declared = &project.imports.declared[next.0 as usize];
        for &used in &project.imports.imports[next.0 as usize] {
            // A `mod name;` says where a file is, not that it is needed.
            if declared.binary_search(&used).is_err() && reached.insert(used) {
                pending.push_back(used);
            }
        }
    }
    reached
}

/// Changed files with functions that have no test inside and that no test imports.
#[must_use]
pub fn untested(project: &Project, files: &[FileId]) -> Vec<FileId> {
    // Where almost nothing has tests, saying it of each file says nothing. In Rust they may be
    // inside.
    let tests = project.files.iter().filter(|file| is_test(&file.path));
    let has_tests = tests.count() * 100 >= project.files.len();
    let is_expected =
        |file: FileId| has_tests || project.files[file.0 as usize].language == Language::Rust;
    let is_tested = |file: FileId| {
        let path = &project.files[file.0 as usize].path;
        let importers = &project.imports.importers[file.0 as usize];
        is_test(path)
            || importers
                .iter()
                .any(|&other| is_test(&project.files[other.0 as usize].path))
    };
    let has_functions = |file: FileId| {
        let path = project.root.join(&project.files[file.0 as usize].path);
        source::read(&project.languages, &path).is_ok_and(|source| {
            let has_inside = source
                .lines
                .iter()
                .any(|line| line.contains("#[cfg(test)]") || line.contains("#[test]"));
            let mut outline = source.outline.iter();
            !has_inside
                && outline
                    .any(|item| matches!(item.kind, SymbolKind::Function | SymbolKind::Method))
        })
    };
    files
        .iter()
        .copied()
        .filter(|&file| is_expected(file) && !is_tested(file) && has_functions(file))
        .collect()
}

/// By the names that the usual tools look for.
pub(super) fn is_test(path: &Path) -> bool {
    let in_folder = path.components().any(|part| {
        let part = part.as_os_str();
        ["tests", "test", "__tests__", "spec"]
            .iter()
            .any(|name| part == *name)
            // `Shop.UnitTests/`, `Shop.Tests/`.
            || part.to_string_lossy().ends_with("Tests")
    });
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let stem = name.split('.').next().unwrap_or_default();
    in_folder
        || stem.starts_with("test_")
        || stem.ends_with("_test")
        || stem.ends_with("_spec")
        || name.contains(".test.")
        || name.contains(".spec.")
        // `FooTests.cs`, `FooTest.java`.
        || [".cs", ".java", ".kt"].iter().any(|end| {
            let stem = name.strip_suffix(end);
            stem.is_some_and(|stem| stem.ends_with("Tests") || stem.ends_with("Test"))
        })
}

/// FNV-1a of the content: the same between versions of the program, unlike the one of the
/// standard library.
fn stamp(path: &Path) -> u64 {
    let bytes = std::fs::read(path).unwrap_or_default();
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_are_known_by_their_names() {
        for path in [
            "test_a.py",
            "tests/a.rs",
            "a.test.ts",
            "src/a_spec.rb",
            "Shop.UnitTests/Fake.cs",
        ] {
            assert!(is_test(Path::new(path)), "{path}");
        }
        for path in ["src/latest.rs", "contest.py", "src/testing.rs"] {
            assert!(!is_test(Path::new(path)), "{path}");
        }
    }
}
