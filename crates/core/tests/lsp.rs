//! Symbols and relations from a real server. Without `rust-analyzer` installed, these
//! tests only say so.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use telescope_rs_core::explorer::{Event, Explorer, Options};
use telescope_rs_core::model::{
    FileId, Language, Languages, LspStatus, Outline, Project, Relations, SymbolKind, SymbolRef,
    SymbolTarget,
};
use telescope_rs_core::query;

#[path = "common/shop.rs"]
mod shop;

const LIB: &str = r#"
pub mod text;
use std::fmt;
pub struct Cart<T> { pub items: Vec<T>, total: u32 }
pub enum Kind { Small, Big { size: u8 } }
pub trait Price { fn price(&self) -> u32; }
impl<T> Cart<T> { pub fn add(&mut self, item: T) { let ação = "ção"; helper(ação); self.items.push(item); } }
impl<T> Price for Cart<T> { fn price(&self) -> u32 { fn hidden() {} hidden(); self.total } }
impl fmt::Display for text::Label { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("x") } }
fn helper(_: &str) {}
"#;
const TEXT: &str = "pub struct Label;\npub fn run() { let mut cart = crate::Cart::<u8> { ..todo!() }; cart.add(1); }\n";

fn create(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    for (path, content) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    root
}

fn all_files(root: &Path) -> BTreeSet<PathBuf> {
    let mut files = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path.clone());
            }
            files.insert(path);
        }
    }
    files
}

/// First event that `pick` accepts. Panics on failures nobody expected.
fn wait<T>(events: &Receiver<Event>, pick: impl Fn(&Event) -> Option<T>) -> T {
    loop {
        let event = events.recv_timeout(Duration::from_secs(60)).unwrap();
        if let Some(found) = pick(&event) {
            return found;
        }
        assert!(!matches!(event, Event::LspFailed { .. }), "{event:?}");
    }
}

fn open(root: PathBuf) -> (Explorer, Receiver<Event>, std::sync::Arc<Project>) {
    let (explorer, events) = Explorer::open(Options {
        root,
        churn_days: 90,
        languages: Languages::default(),
        base: None,
    });
    let project = wait(&events, |event| match event {
        Event::ProjectReady(project) => Some(project.clone()),
        _ => None,
    });
    (explorer, events, project)
}

fn labels(targets: &[SymbolTarget]) -> Vec<(&str, Option<FileId>, u32)> {
    targets
        .iter()
        .map(|target| (target.label.as_str(), target.file, target.location.line))
        .collect()
}

#[test]
fn symbols_and_relations_of_a_rust_file() {
    // `rustup` leaves a `rust-analyzer` that only fails when the component is not there.
    if !std::process::Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        eprintln!("rust-analyzer is not installed: nothing was tested");
        return;
    }
    // The space and the accent check the addresses.
    let root = create(
        "lsp projeto ção",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n",
            ),
            (
                "build.rs",
                "fn main() { std::fs::write(\"ran\", \"\").unwrap(); }",
            ),
            ("src/lib.rs", LIB),
            ("src/text.rs", TEXT),
        ],
    );
    let before = all_files(&root);
    let (explorer, events, project) = open(root.clone());
    let file = |path: &str| query::file_at(&project, Path::new(path)).unwrap();
    let (lib, text) = (file("src/lib.rs"), file("src/text.rs"));

    explorer.request_outline(lib);
    let outline = wait(&events, |event| match event {
        Event::OutlineReady(outline) => Some(outline.clone()),
        _ => None,
    });
    assert_eq!(
        shape(&outline),
        [
            "Module text",
            "Struct Cart: Field items, Field total, Method add, Impl impl Price for Cart<T>, > Method price",
            "Enum Kind: Variant Small, Variant Big, > Field size",
            "Interface Price: Method price",
            "Impl impl fmt::Display for text::Label: Method fmt",
            "Function helper",
        ]
    );

    wait(&events, |event| {
        let ready = Event::Lsp {
            language: Language::Rust,
            status: LspStatus::Ready,
        };
        (*event == ready).then_some(())
    });
    let relations = |name: &str, kind: SymbolKind| {
        let index = outline
            .symbols
            .iter()
            .position(|symbol| symbol.name == name && symbol.kind == kind)
            .unwrap();
        let asked = SymbolRef { file: lib, index };
        explorer.request_relations(asked);
        wait(&events, |event| match event {
            Event::RelationsReady { symbol, relations } if *symbol == asked => {
                Some(relations.clone())
            }
            _ => None,
        })
    };

    let Relations::Calls { callers, callees } = relations("add", SymbolKind::Method) else {
        panic!("a method has calls");
    };
    assert_eq!(labels(&callers), [("run", Some(text), 2)]);
    assert!(labels(&callees).contains(&("helper", Some(lib), 10)));
    // `Vec::push` is in the standard library, outside the project.
    assert!(
        callees
            .iter()
            .any(|target| target.label == "push" && target.file.is_none())
    );

    let Relations::Implementations(list) = relations("Price", SymbolKind::Interface) else {
        panic!("a trait has implementations");
    };
    assert_eq!(list.len(), 1);
    assert!(list[0].label.starts_with("impl<T> Price for Cart<T>"));

    let Relations::References(list) = relations("Cart", SymbolKind::Struct) else {
        panic!("a struct has references");
    };
    assert!(list.iter().any(|target| target.file == Some(text)));

    // Read only: no `Cargo.lock`, no `target`, and the build script did not run.
    assert_eq!(all_files(&root), before);
}

/// Each group as text, with `>` before what is nested.
fn shape(outline: &Outline) -> Vec<String> {
    let describe = |index: usize| {
        let symbol = &outline.symbols[index];
        format!("{:?} {}", symbol.kind, symbol.name)
    };
    query::symbol_groups(outline)
        .iter()
        .map(|group| {
            let members: Vec<_> = group
                .members
                .iter()
                .map(|member| format!("{}{}", "> ".repeat(member.depth), describe(member.symbol)))
                .collect();
            match members.as_slice() {
                [] => describe(group.head),
                _ => format!("{}: {}", describe(group.head), members.join(", ")),
            }
        })
        .collect()
}

#[test]
fn without_the_server_the_text_answers() {
    if std::process::Command::new("typescript-language-server")
        .arg("--version")
        .output()
        .is_ok()
    {
        eprintln!("typescript-language-server is installed: nothing was tested");
        return;
    }
    let root = shop::create();
    let (explorer, events, _) = open(root);
    explorer.request_outline(FileId(0));
    let status = wait(&events, |event| match event {
        Event::Lsp {
            status: LspStatus::Unavailable(reason),
            ..
        } => Some(reason.clone()),
        _ => None,
    });
    assert_eq!(status, "typescript-language-server not found");
    // The text of the file answers in its place.
    wait(&events, |event| match event {
        Event::OutlineReady(outline) => (outline.file == FileId(0)).then_some(()),
        _ => None,
    });
}
