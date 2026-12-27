//! Acceptance criteria for the scan, against this repository and small projects.
//! Remove the `#[ignore]` when you reach the iteration it names.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use telescope_rs_core::model::{FileId, FolderId, Languages, Link, Project};
use telescope_rs_core::scan::ScanError;
use telescope_rs_core::{git, query, rules, scan};

#[path = "common/shop.rs"]
mod shop;

/// Creates a temporary project.
fn create(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    for (path, content) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    root
}

fn all_paths(project: &Project) -> Vec<&str> {
    project
        .files
        .iter()
        .map(|file| file.path.to_str().unwrap())
        .collect()
}

fn read(root: &Path) -> Project {
    scan::scan(root, 90, &Languages::default(), |_| {}).unwrap()
}

fn open_shop() -> Project {
    read(&shop::create())
}

/// This repository.
fn open_itself() -> Project {
    read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn paths(project: &Project, files: &[FileId]) -> Vec<PathBuf> {
    files
        .iter()
        .map(|id| project.files[id.0 as usize].path.clone())
        .collect()
}

fn module_names(project: &Project) -> Vec<&str> {
    project
        .modules
        .iter()
        .map(|module| module.name.as_str())
        .collect()
}

#[test]
fn typescript_single_package_is_split_by_folder() {
    let project = open_shop();
    assert_eq!(module_names(&project), ["catalog", "checkout", "core"]);
}

#[test]
fn typescript_neighbors_of_cart_store() {
    let project = open_shop();
    let file = query::file_at(&project, Path::new("src/checkout/cart/cartStore.ts")).unwrap();
    let neighbors = query::neighbors(&project, file);
    assert_eq!(
        paths(&project, neighbors.importers),
        [
            Path::new("src/checkout/cart/CartPage.tsx"),
            Path::new("src/checkout/cart/index.ts"),
            Path::new("src/checkout/flow/submitOrder.ts"),
        ]
    );
    assert_eq!(
        paths(&project, neighbors.imports),
        [
            Path::new("src/catalog/products/index.ts"),
            Path::new("src/core/domain/money.ts")
        ]
    );
}

#[test]
fn rust_workspace_modules_are_crates() {
    let project = open_itself();
    let names = module_names(&project);
    for name in [
        "telescope-rs-core",
        "telescope-rs-editor",
        "telescope-rs-tui",
    ] {
        assert!(names.contains(&name), "{names:?}");
    }
}

#[test]
fn rust_neighbors_follow_use_and_mod() {
    let project = open_itself();
    let file = query::file_at(&project, Path::new("crates/core/src/layers.rs")).unwrap();
    let neighbors = query::neighbors(&project, file);
    // `mod` in one, `use` in the other.
    let importers = paths(&project, neighbors.importers);
    assert!(
        importers.contains(&"crates/core/src/lib.rs".into()),
        "{importers:?}"
    );
    let imports = paths(&project, neighbors.imports);
    assert!(
        imports.contains(&"crates/core/src/model.rs".into()),
        "{imports:?}"
    );
}

#[test]
fn layers_go_from_entry_to_base() {
    let project = open_shop();
    let layers: Vec<Vec<&str>> = project
        .layering
        .layers
        .iter()
        .map(|layer| {
            layer
                .iter()
                .map(|id| project.modules[id.0 as usize].name.as_str())
                .collect()
        })
        .collect();
    assert_eq!(layers, [["checkout"], ["catalog"], ["core"]]);
    assert!(project.layering.cycles.is_empty());
}

#[test]
fn walk_skips_ignored_and_declaration_files() {
    let root = create(
        "ignored",
        &[
            (".gitignore", "generated/\n"),
            ("generated/a.ts", ""),
            ("node_modules/lib/index.ts", ""),
            ("types.d.ts", ""),
            ("b.ts", ""),
            ("a/c.ts", ""),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    assert_eq!(all_paths(&project), ["a/c.ts", "b.ts"]);
}

#[test]
fn files_belong_to_the_nearest_valid_manifest() {
    let root = create(
        "manifests",
        &[
            ("Cargo.toml", "[workspace]\n"),
            ("build.rs", ""),
            ("a/Cargo.toml", "[package]\nname = \"crate-a\"\n"),
            ("a/src/lib.rs", ""),
            ("a/web/package.json", "{}"),
            ("a/web/x.ts", ""),
            ("broken/Cargo.toml", "[package\n"),
            ("broken/src/lib.rs", ""),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    assert_eq!(module_names(&project), ["manifests", "crate-a", "web"]);
    let files_of = |module: usize| {
        paths(
            &project,
            &query::files_under(&project, project.modules[module].root),
        )
    };
    assert_eq!(
        files_of(0),
        [Path::new("broken/src/lib.rs"), Path::new("build.rs")]
    );
    assert_eq!(files_of(1), [Path::new("a/src/lib.rs")]);
    assert_eq!(files_of(2), [Path::new("a/web/x.ts")]);
}

#[test]
fn loose_files_of_a_split_package_keep_its_name() {
    let root = create(
        "split",
        &[
            ("Cargo.toml", "[package]\nname = \"package-name\"\n"),
            ("src/main.rs", ""),
            ("src/net/http/get.rs", ""),
            ("tests/e2e.rs", ""),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    assert_eq!(module_names(&project), ["package-name", "net"]);
    assert_eq!(
        paths(
            &project,
            &query::files_under(&project, project.modules[0].root)
        ),
        [Path::new("src/main.rs"), Path::new("tests/e2e.rs")]
    );
}

#[test]
fn ids_are_positions_and_folders_link_both_ways() {
    let project = open_shop();
    for (index, module) in project.modules.iter().enumerate() {
        assert_eq!(module.id.0 as usize, index);
        let root = &project.folders[module.root.0 as usize];
        assert_eq!((root.module, root.parent), (module.id, None));
    }
    for (index, folder) in project.folders.iter().enumerate() {
        assert_eq!(folder.id.0 as usize, index);
        for child in &folder.folders {
            let child = &project.folders[child.0 as usize];
            assert_eq!(
                (child.module, child.parent),
                (folder.module, Some(folder.id))
            );
        }
    }
    for (index, file) in project.files.iter().enumerate() {
        assert_eq!(file.id.0 as usize, index);
        assert!(
            project.folders[file.folder.0 as usize]
                .files
                .contains(&file.id)
        );
    }
}

#[test]
fn file_at_accepts_absolute_and_relative_paths() {
    let project = open_shop();
    let relative = Path::new("src/core/domain/money.ts");
    let file = query::file_at(&project, relative);
    assert!(file.is_some());
    assert_eq!(query::file_at(&project, &project.root.join(relative)), file);
    assert_eq!(query::file_at(&project, Path::new("src/core")), None);
}

#[test]
fn unusable_roots_are_errors() {
    let root = create("no-code", &[("readme.md", "")]);
    let scan = |root: &Path| scan::scan(root, 90, &Languages::default(), |_| {});
    assert!(matches!(scan(&root), Err(ScanError::NoSources(_))));
    for path in ["readme.md", "missing"] {
        assert!(matches!(
            scan(&root.join(path)),
            Err(ScanError::NotADirectory(_))
        ));
    }
}

fn folder_at(project: &Project, path: &str) -> FolderId {
    project
        .folders
        .iter()
        .find(|folder| folder.path == Path::new(path))
        .unwrap()
        .id
}

fn folder_weights<'a>(project: &'a Project, links: &[Link<FolderId>]) -> Vec<(&'a str, u32)> {
    links
        .iter()
        .map(|link| {
            let path = &project.folders[link.to.0 as usize].path;
            (path.to_str().unwrap(), link.weight)
        })
        .collect()
}

#[test]
fn modules_that_import_each_other_form_a_cycle() {
    let root = create(
        "cycle",
        &[
            ("package.json", "{}"),
            ("src/app/main.ts", "import '../a/x';"),
            ("src/a/x.ts", "import '../b/y'; import '../b/z';"),
            ("src/b/y.ts", "import '../a/x';"),
            ("src/b/z.ts", "import '../base/w';"),
            ("src/base/w.ts", ""),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    assert_eq!(module_names(&project), ["a", "app", "b", "base"]);
    let [a, app, b, base] = [0, 1, 2, 3].map(|index: usize| project.modules[index].id);
    assert_eq!(project.layering.layers, [vec![app], vec![a, b], vec![base]]);
    assert_eq!(project.layering.cycles, [vec![a, b]]);

    let links = query::module_links(&project, a);
    assert_eq!(links.uses, [Link { to: b, weight: 2 }]);
    assert_eq!(
        links.used_by,
        [Link { to: app, weight: 1 }, Link { to: b, weight: 1 }]
    );
}

#[test]
fn folder_links_group_the_other_side() {
    let root = create(
        "folders",
        &[
            ("a/package.json", "{}"),
            ("a/loose.ts", "import './one/deep/x';"),
            (
                "a/one/deep/x.ts",
                "import '../y'; import '../../two/in/z'; import '../../two/w'; import '../../../b/q/v';",
            ),
            ("a/one/y.ts", ""),
            ("a/two/in/z.ts", ""),
            ("a/two/w.ts", ""),
            ("b/package.json", "{}"),
            ("b/q/v.ts", ""),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();

    let one = query::folder_links(&project, folder_at(&project, "a/one"));
    assert_eq!(
        folder_weights(&project, &one.uses),
        [("a/two", 2), ("b", 1)]
    );
    assert_eq!(folder_weights(&project, &one.used_by), [("a", 1)]);

    let deep = query::folder_links(&project, folder_at(&project, "a/one/deep"));
    assert_eq!(
        folder_weights(&project, &deep.uses),
        [("a/two", 2), ("a/one", 1), ("b", 1)]
    );

    let loose = query::loose_links(&project, folder_at(&project, "a"));
    assert_eq!(folder_weights(&project, &loose.uses), [("a/one", 1)]);
    let loose = query::loose_links(&project, folder_at(&project, "a/one"));
    assert_eq!(
        folder_weights(&project, &loose.used_by),
        [("a/one/deep", 1)]
    );
}

/// Runs git without the settings of whoever runs the tests.
fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn commits_are_counted_relative_to_the_root() {
    let root = create("history", &[("web/olá você.ts", ""), ("other.ts", "")]);
    git(&root, &["init", "-q"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "one"]);
    fs::write(root.join("web/olá você.ts"), "export {};").unwrap();
    git(&root, &["commit", "-q", "-a", "-m", "two"]);
    fs::write(root.join("web/new.ts"), "").unwrap();

    let project = scan::scan(&root.join("web"), 90, &Languages::default(), |_| {}).unwrap();
    let commits: Vec<_> = project
        .files
        .iter()
        .map(|file| (file.path.to_str().unwrap(), file.commits))
        .collect();
    assert_eq!(commits, [("new.ts", 0), ("olá você.ts", 2)]);
}

#[test]
fn missing_history_is_not_an_error() {
    assert!(scan::churn::commits(Path::new("/does/not/exist"), 90).is_empty());
}

#[test]
fn search_puts_modules_first_and_exact_names_before_the_rest() {
    let project = open_shop();
    let search = |text: &str| -> Vec<String> {
        query::search(&project, text, 10)
            .into_iter()
            .map(|hit| match hit {
                query::Hit::Module(id) => project.modules[id.0 as usize].name.clone(),
                query::Hit::Folder(id) => {
                    format!("{}/", project.folders[id.0 as usize].path.display())
                }
                query::Hit::File(id) => project.files[id.0 as usize].path.display().to_string(),
            })
            .collect()
    };
    assert_eq!(
        search("CART"),
        [
            "src/checkout/cart/",
            "src/checkout/cart/CartPage.tsx",
            "src/checkout/cart/cartStore.ts",
            "src/checkout/cart/index.ts",
        ]
    );
    assert_eq!(search("money"), ["src/core/domain/money.ts"]);
    assert_eq!(search("core")[0], "core");
    assert_eq!(search(""), [""; 0]);
    assert_eq!(search("nothing like this"), [""; 0]);
    assert_eq!(query::search(&project, "s", 2).len(), 2);
}

#[test]
fn history_shows_what_changes_together_and_what_the_branch_changes() {
    let root = create(
        "history-branch",
        &[("a.rs", ""), ("b.rs", ""), ("c.rs", "")],
    );
    git(&root, &["init", "-q", "-b", "main"]);
    for round in 0..3 {
        for file in ["a.rs", "b.rs"] {
            fs::write(root.join(file), format!("// {round}")).unwrap();
        }
        git(&root, &["add", "."]);
        git(&root, &["commit", "-m", "x"]);
    }
    git(&root, &["checkout", "-b", "work"]);
    fs::write(root.join("c.rs"), "// new").unwrap();
    fs::remove_file(root.join("b.rs")).unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-m", "y"]);

    // An editor's change, not committed yet.
    fs::write(root.join("a.rs"), "// mine\n// 2").unwrap();
    let blame = git::blame(&root, Path::new("a.rs"), None).unwrap();
    assert_eq!(blame.lines, [None, Some(0)]);
    assert_eq!(blame.commits[0].author, "test");
    git(&root, &["checkout", "a.rs"]);

    let subjects = |path: &str| -> Vec<String> {
        let filter = git::Filter {
            path: path.into(),
            ..git::Filter::default()
        };
        let entries = git::commits(&root, &filter, 10).unwrap();
        entries
            .into_iter()
            .map(|entry| entry.commit.subject)
            .collect()
    };
    assert_eq!(subjects("a.rs"), ["x", "x", "x"]);
    assert_eq!(subjects(""), ["y", "x", "x", "x"]);
    let filter = git::Filter {
        path: "c.rs".into(),
        ..git::Filter::default()
    };
    let last = &git::commits(&root, &filter, 10).unwrap()[0].commit.hash;
    let patch = git::show(&root, last).unwrap();
    assert_eq!(
        patch.files().collect::<Vec<_>>(),
        ["b.rs", "c.rs"].map(PathBuf::from)
    );
    assert!(git::show(&root, "--output=stolen").is_err());
    assert!(git::blame(&root, Path::new("not here"), None).is_err());
    assert!(!root.join("stolen").exists());

    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let recent = query::recent(
        &project,
        &[query::file_at(&project, Path::new("a.rs")).unwrap()],
    );
    assert_eq!(recent.last.unwrap().subject, "x");
    assert_eq!(recent.authors, [("test", 3)]);
    let diff = scan::diff::since(&project, "main").unwrap();
    assert_eq!(paths(&project, &diff.files), [Path::new("c.rs")]);
    assert_eq!(diff.others, [Path::new("b.rs")]);
    let error = scan::diff::since(&project, "--output=x").unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("could not compare with --output=x"),
        "{error}"
    );
    assert!(!root.join("x...HEAD").exists());

    git(&root, &["checkout", "main"]);
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let pairs = query::hidden_coupling(&project);
    assert_eq!(pairs.len(), 1);
    assert_eq!(
        paths(&project, &[pairs[0].a, pairs[0].b]),
        ["a.rs", "b.rs"].map(PathBuf::from)
    );
    assert_eq!(pairs[0].commits, 3);
}

#[test]
fn modules_say_what_they_are_and_what_they_use() {
    let root = create(
        "cards",
        &[
            (
                "a/Cargo.toml",
                "[package]\nname = \"a\"\ndescription = \"The **first**.\"\n[dependencies]\nserde-json = \"1\"\nb = { path = \"../b\" }\n",
            ),
            (
                "a/src/lib.rs",
                "use b::B; use std::fs; pub fn run() { serde_json::to_string(&1); }",
            ),
            ("b/Cargo.toml", "[package]\nname = \"b\"\n"),
            (
                "b/README.md",
                "# b\n\n![badge](x)\n\nThe second\none.\n\nMore.",
            ),
            ("b/src/lib.rs", "//! Not this.\npub struct B;"),
            ("web/package.json", "{ \"name\": \"web\" }"),
            (
                "web/index.ts",
                "import 'react/jsx'; import '@org/ui/button'; import './x'; import 'node:fs';",
            ),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let cards: Vec<_> = project
        .modules
        .iter()
        .map(|module| (module.summary.as_deref(), module.offers.join(" ")))
        .collect();
    assert_eq!(
        cards,
        [
            (Some("The first."), "run".to_owned()),
            (Some("The second one."), "B".to_owned()),
            (None, String::new()),
        ]
    );
    let libraries: Vec<_> = query::libraries(&project)
        .into_iter()
        .map(|library| library.name)
        .collect();
    assert_eq!(libraries, ["@org/ui", "react", "serde_json"]);
}

#[test]
fn rules_find_forbidden_imports() {
    let project = open_shop();
    let check = |text: &str| {
        let rules: rules::Rules = toml::from_str(text).unwrap();
        rules::check(&project, &rules)
    };
    let found = check("[[forbid]]\nfrom = \"checkout\"\nto = [\"core\", \"catalog\"]").unwrap();
    assert!(!found.is_empty());
    for violation in &found {
        let from = &project.files[violation.from.0 as usize].path;
        assert!(from.starts_with("src/checkout"), "{from:?}");
    }
    assert!(
        check("[[forbid]]\nfrom = \"core\"\nto = [\"*\"]")
            .unwrap()
            .is_empty()
    );
    let error = check("[[forbid]]\nfrom = \"typo\"\nto = [\"core\"]").unwrap_err();
    assert_eq!(error.to_string(), "no module is called “typo”");
}

#[test]
fn a_folder_is_a_graph_in_layers() {
    let root = create(
        "folder-graph",
        &[
            ("src/m/top.ts", "import './in/x'; import './low';"),
            ("src/m/in/x.ts", "import '../low'; import './y';"),
            ("src/m/in/y.ts", "import '../low';"),
            ("src/m/low.ts", "import '../n/z';"),
            ("src/m/alone.ts", ""),
            ("src/n/z.ts", ""),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let file = |path: &str| query::file_at(&project, Path::new(path)).unwrap();
    let low = file("src/m/low.ts");
    let folder = project.files[low.0 as usize].folder;
    let inner = project.files[file("src/m/in/x.ts").0 as usize].folder;
    let graph = query::folder_graph(&project, folder);
    let (top, inner, low) = (
        query::Part::File(file("src/m/top.ts")),
        query::Part::Folder(inner),
        query::Part::File(low),
    );
    assert_eq!(graph.layers, [vec![top], vec![inner], vec![low]]);
    assert_eq!(graph.apart, [query::Part::File(file("src/m/alone.ts"))]);
    let links: Vec<_> = graph
        .links
        .iter()
        .map(|link| (link.from, link.to, link.weight))
        .collect();
    assert_eq!(links.len(), 3);
    // Both files of the subfolder import it; the one between them does not count.
    assert!(links.contains(&(inner, low, 2)));
}

#[test]
fn declaring_a_module_is_not_an_edge_of_the_folder() {
    let root = create(
        "folder-declarations",
        &[
            ("Cargo.toml", "[package]\nname = \"a\"\n"),
            ("src/lib.rs", "mod low; mod top; mod used; pub use used::U;"),
            ("src/low.rs", "pub struct L;"),
            ("src/top.rs", "use crate::low::L;"),
            ("src/used.rs", "pub struct U;"),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let file = |path: &str| query::file_at(&project, Path::new(path)).unwrap();
    let lib = file("src/lib.rs");
    // Everywhere else it still counts: it is how the crate reaches the file.
    assert_eq!(query::neighbors(&project, lib).imports.len(), 3);
    let graph = query::folder_graph(&project, project.files[lib.0 as usize].folder);
    let links: Vec<_> = graph
        .links
        .iter()
        .map(|link| (link.from, link.to))
        .collect();
    let part = |path| query::Part::File(file(path));
    assert_eq!(
        links,
        [
            (part("src/lib.rs"), part("src/used.rs")),
            (part("src/top.rs"), part("src/low.rs")),
        ]
    );
}

#[test]
fn the_file_of_the_module_is_in_the_graph_of_its_folder() {
    let root = create(
        "module-file",
        &[
            ("Cargo.toml", "[package]\nname = \"a\"\n"),
            ("src/lib.rs", "mod scan;\nmod bare;\n"),
            (
                "src/scan.rs",
                "mod walk;\nmod churn;\nfn a() { walk::go(); churn::go() }\n",
            ),
            ("src/scan/walk.rs", "pub fn go() {}\n"),
            ("src/scan/churn.rs", "pub fn go() {}\n"),
            // Only declares: there is nothing to show about it.
            ("src/bare.rs", "mod one;\n"),
            ("src/bare/one.rs", "pub fn go() {}\n"),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let file = |path: &str| query::file_at(&project, Path::new(path)).unwrap();
    let folder = |path: &str| project.files[file(path).0 as usize].folder;
    let part = |path| query::Part::File(file(path));

    let graph = query::folder_graph(&project, folder("src/scan/walk.rs"));
    assert_eq!(graph.layers[0], [part("src/scan.rs")]);
    assert_eq!(graph.links.len(), 2);
    assert!(graph.apart.is_empty());

    let graph = query::folder_graph(&project, folder("src/bare/one.rs"));
    assert_eq!(graph.apart, [part("src/bare/one.rs")]);
    assert!(graph.layers.is_empty());
}

/// Names of the files in each cycle.
fn cycles(project: &Project) -> Vec<Vec<PathBuf>> {
    let cycles = query::file_cycles(project);
    cycles.iter().map(|cycle| paths(project, cycle)).collect()
}

#[test]
fn a_module_and_what_is_inside_of_it_are_not_a_cycle() {
    let root = create(
        "nested",
        &[
            ("Cargo.toml", "[package]\nname = \"nested\""),
            ("src/lib.rs", "mod git; mod panel;"),
            ("src/git.rs", "mod log; pub struct Commit; use log::Log;"),
            ("src/git/log.rs", "use super::Commit; pub struct Log;"),
            ("src/panel.rs", "pub struct Panel;"),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    assert!(cycles(&project).is_empty());
    assert!(project.layering.cycles.is_empty());
}

#[test]
fn a_cycle_through_the_outside_of_a_module_is_found() {
    let root = create(
        "nested-outside",
        &[
            ("Cargo.toml", "[package]\nname = \"nested\""),
            ("src/lib.rs", "mod app; mod panel;"),
            (
                "src/app.rs",
                "mod git; pub struct App; use crate::panel::Panel; use git::Tab;",
            ),
            ("src/app/git.rs", "use super::App; pub struct Tab;"),
            (
                "src/panel.rs",
                "use crate::app::git::Tab; pub struct Panel;",
            ),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let expected = ["src/app.rs", "src/app/git.rs", "src/panel.rs"].map(PathBuf::from);
    let mut found = cycles(&project);
    for cycle in &mut found {
        cycle.sort_by_key(|path| expected.iter().position(|other| other == path));
    }
    assert_eq!(found, [expected.to_vec()]);
}

#[test]
fn a_cycle_from_what_is_inside_of_a_module_to_the_outside_is_found() {
    let root = create(
        "nested-mixed",
        &[
            ("Cargo.toml", "[package]\nname = \"nested\""),
            ("src/lib.rs", "mod lsp; mod panel;"),
            (
                "src/lsp.rs",
                "mod client; mod transport; pub struct Error; use client::Client;",
            ),
            (
                "src/lsp/client.rs",
                "use crate::panel::Panel; pub struct Client;",
            ),
            ("src/lsp/transport.rs", "use super::Error; pub struct Pipe;"),
            (
                "src/panel.rs",
                "use crate::lsp::transport::Pipe; pub struct Panel;",
            ),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    assert_eq!(cycles(&project).concat().len(), 4);
}

#[test]
fn a_draft_comes_before_the_content_is_read() {
    let root = shop::create();
    let is_found = AtomicBool::new(false);
    let mut draft = None;
    let scanned = scan::scan_in_steps(
        &root,
        90,
        &Languages::default(),
        |_| assert!(is_found.load(Ordering::Relaxed), "read before the draft"),
        |found| {
            is_found.store(true, Ordering::Relaxed);
            draft = Some(found);
        },
    );
    let ((project, _), draft) = (scanned.unwrap(), draft.unwrap());
    assert_eq!(all_paths(&draft), all_paths(&project));
    assert_eq!(module_names(&draft), module_names(&project));
    assert!(draft.imports.imports.iter().all(Vec::is_empty));
    let mut imports = project.imports.imports.iter();
    assert!(imports.any(|imports| !imports.is_empty()));
}
