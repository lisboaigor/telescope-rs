//! Where to look first, and what looks out of place.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::Path;

use crate::model::{Coupling, FileId, Link, ModuleId, Project, SourceFile};

/// Files to start reading by, in three groups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadingList {
    /// Where the programs and the packages start.
    pub entries: Vec<FileId>,
    /// The most imported.
    pub heart: Vec<FileId>,
    /// Imported **and** changed a lot: where a change is riskier.
    pub hot: Vec<FileId>,
}

/// The files that explain the most, up to `limit` in each group.
#[must_use]
pub fn reading_list(project: &Project, limit: usize) -> ReadingList {
    let importers = |file: &SourceFile| project.imports.importers[file.id.0 as usize].len();
    let top = |score: &dyn Fn(&SourceFile) -> usize| {
        let mut files: Vec<_> = project
            .files
            .iter()
            // Files that only gather others rise too high without explaining anything.
            .filter(|file| !is_index(&file.path) && score(file) > 0)
            .collect();
        files.sort_by_key(|file| Reverse(score(file)));
        files.iter().take(limit).map(|file| file.id).collect()
    };
    let mut entries: Vec<_> = project
        .files
        .iter()
        .filter(|file| {
            let is_by_name = is_entry(&file.path) && !is_support(&file.path);
            is_by_name || is_program(project, file.id)
        })
        .collect();
    // Programs before libraries, and the shallowest first.
    entries.sort_by_key(|file| {
        let is_declared = is_program(project, file.id);
        (
            !is_declared && is_index(&file.path),
            file.path.components().count(),
        )
    });
    ReadingList {
        entries: entries.iter().take(limit).map(|file| file.id).collect(),
        heart: top(&importers),
        // One importer or one commit is not a sign of anything.
        hot: top(&|file| match (importers(file), file.commits as usize) {
            (0 | 1, _) | (_, 0 | 1) => 0,
            (importers, commits) => importers * commits,
        }),
    }
}

/// Files nobody imports and that do not look like something started from outside. It
/// is a suspicion: loading by name, or by a framework, does not show in the imports.
#[must_use]
pub fn loose_files(project: &Project) -> Vec<FileId> {
    project
        .files
        .iter()
        .filter(|file| project.imports.importers[file.id.0 as usize].is_empty())
        .filter(|file| {
            let is_started = is_entry(&file.path)
                || is_support(&file.path)
                || is_route(&file.path)
                || is_program(project, file.id);
            !is_started
        })
        .map(|file| file.id)
        .collect()
}

/// Files that change together without either importing the other, from the strongest
/// pair to the weakest. In at least half of the commits of the least changed one.
#[must_use]
pub fn hidden_coupling(project: &Project) -> Vec<Coupling> {
    let commits = |file: FileId| project.files[file.0 as usize].commits;
    let imports = |from: FileId, to: FileId| {
        let imports = &project.imports.imports[from.0 as usize];
        imports.binary_search(&to).is_ok()
    };
    project
        .couplings
        .iter()
        .filter(|pair| !imports(pair.a, pair.b) && !imports(pair.b, pair.a))
        .filter(|pair| pair.commits * 2 >= commits(pair.a).min(commits(pair.b)))
        .copied()
        .collect()
}

/// A library from outside the project and who uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    /// Name in the code.
    pub name: String,
    /// Files that import it.
    pub files: Vec<FileId>,
    /// The same files counted by module.
    pub modules: Vec<Link<ModuleId>>,
}

/// Libraries, from the most to the least used.
#[must_use]
pub fn libraries(project: &Project) -> Vec<Library> {
    let mut users: BTreeMap<&str, Vec<FileId>> = BTreeMap::new();
    for (file, names) in project.files.iter().zip(&project.imports.external) {
        for name in names {
            users.entry(name).or_default().push(file.id);
        }
    }
    let mut libraries: Vec<_> = users
        .into_iter()
        .map(|(name, files)| Library {
            name: name.to_owned(),
            modules: super::by_module(project, files.iter().copied()),
            files,
        })
        .collect();
    libraries.sort_by_key(|library| Reverse(library.files.len()));
    libraries
}

/// Whether a manifest declares the file as a program.
fn is_program(project: &Project, file: FileId) -> bool {
    let module = &project.modules[super::module_of(project, file).0 as usize];
    module.programs.contains(&file)
}

/// Name without any extension: `cart.test.ts` is `cart`.
fn stem(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.split('.').next().unwrap_or_default().to_owned()
}

fn is_index(path: &Path) -> bool {
    matches!(stem(path).as_str(), "index" | "mod" | "lib")
}

/// Where a program or a package starts, going by the name and the place.
fn is_entry(path: &Path) -> bool {
    let folder = path.parent().and_then(Path::file_name);
    let is_at =
        |names: &[&str]| folder.is_some_and(|folder| names.iter().any(|name| folder == *name));
    match stem(path).as_str() {
        "main" => true,
        // The first screen of a Next.js application.
        "page" => is_route(path) && is_at(&["app"]),
        "lib" => is_at(&["src"]),
        // The one of an inner folder only gathers that folder.
        "index" => is_at(&["src"]) || path.components().count() <= 1 || is_at(&["bin"]),
        _ => is_at(&["bin"]),
    }
}

/// Files Next.js finds by name inside `app/`, or by place inside `pages/`.
fn is_route(path: &Path) -> bool {
    const NAMES: [&str; 10] = [
        "page",
        "layout",
        "route",
        "loading",
        "error",
        "global-error",
        "not-found",
        "template",
        "default",
        "middleware",
    ];
    let is_typescript = path
        .extension()
        .is_some_and(|extension| extension == "ts" || extension == "tsx");
    let is_under = |name: &str| {
        path.parent()
            .into_iter()
            .flat_map(Path::components)
            .any(|part| part.as_os_str() == name)
    };
    let stem = stem(path);
    let is_known = NAMES.contains(&stem.as_str()) && (is_under("app") || stem == "middleware");
    is_typescript && (is_known || is_under("pages"))
}

/// Tests, examples and settings: started by a tool, and not what explains the project.
fn is_support(path: &Path) -> bool {
    const FOLDERS: [&str; 8] = [
        "tests",
        "test",
        "__tests__",
        "examples",
        "benches",
        "fixtures",
        "e2e",
        "scripts",
    ];
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let has_mark = [".test.", ".spec.", ".config.", ".stories.", ".d."]
        .iter()
        .any(|mark| name.contains(mark));
    let is_in_folder = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .any(|part| FOLDERS.iter().any(|folder| part.as_os_str() == *folder));
    has_mark || is_in_folder || name == "build.rs"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_are_told_by_the_name_and_the_place() {
        for (path, expected) in [
            ("src/app/cart/page.tsx", true),
            ("src/app/cart/Cart.tsx", false),
            ("src/view/page.tsx", false),
            ("src/app/layout.rs", false),
            ("pages/cart.tsx", true),
        ] {
            assert_eq!(is_route(Path::new(path)), expected, "{path}");
        }
    }

    #[test]
    fn entries_and_support_are_told_by_the_path() {
        for (path, entry, support) in [
            ("src/main.rs", true, false),
            ("crates/a/src/lib.rs", true, false),
            ("src/bin/tool.rs", true, false),
            ("web/src/index.ts", true, false),
            ("web/src/cart/index.ts", false, false),
            ("web/src/app/page.tsx", true, false),
            ("web/src/app/cart/page.tsx", false, false),
            ("src/cart.rs", false, false),
            ("src/cart.test.ts", false, true),
            ("crates/a/tests/cart.rs", false, true),
            ("vite.config.ts", false, true),
            ("build.rs", false, true),
        ] {
            let path = Path::new(path);
            assert_eq!(
                (is_entry(path), is_support(path)),
                (entry, support),
                "{path:?}"
            );
        }
    }
}
