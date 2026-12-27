//! The life cycle of the [`Explorer`], as a UI sees it.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use telescope_rs_core::explorer::{Event, Explorer, Options};
use telescope_rs_core::lsp::convert::Encoding;
use telescope_rs_core::lsp::host::Host;
use telescope_rs_core::model::{Languages, LspStatus};
use telescope_rs_core::query;

fn options(root: PathBuf) -> Options {
    Options {
        root,
        churn_days: 90,
        languages: Languages::default(),
        base: None,
    }
}

#[test]
fn scans_rescans_and_stops_when_dropped() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (explorer, events) = Explorer::open(options(root));
    explorer.rescan();
    drop(explorer);
    // The iterator only ends if the thread finishes and drops the channel.
    let ready = events
        .iter()
        .filter(|event| matches!(event, Event::ProjectReady(_)))
        .count();
    assert_eq!(ready, 2);
}

#[test]
fn failures_arrive_as_events() {
    let (_explorer, events) = Explorer::open(options(PathBuf::from("/does/not/exist")));
    assert_eq!(
        events.recv(),
        Ok(Event::ScanFailed("/does/not/exist is not a folder".into()))
    );
}

/// An editor with a server that knows one symbol.
#[derive(Debug)]
struct Editor;

impl Host for Editor {
    fn server(&self, file: &Path) -> Option<Encoding> {
        file.ends_with("lib.rs").then_some(Encoding::Utf8)
    }

    fn request(&self, _: &Path, method: &str, _: Value) -> Result<Value, String> {
        assert_eq!(method, "textDocument/documentSymbol");
        let start = json!({ "line": 0, "character": 0 });
        let range = json!({ "start": start, "end": start });
        Ok(
            json!([{ "name": "from_the_editor", "kind": 12, "range": range, "selectionRange": range }]),
        )
    }
}

#[test]
fn the_server_of_the_host_is_used_and_no_other_is_started() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    let (explorer, events) = Explorer::open_with(options(root), Some(Box::new(Editor)));
    let Some(Event::ProjectReady(project)) = events.iter().find(is_ready) else {
        panic!("no project");
    };
    let file = query::file_at(&project, Path::new("src/lib.rs")).unwrap();
    explorer.request_outline(file);
    let status = events.recv().unwrap();
    assert!(
        matches!(&status, Event::Lsp { status, .. } if *status == LspStatus::Shared),
        "{status:?}"
    );
    let Event::OutlineReady(outline) = events.recv().unwrap() else {
        panic!("no outline");
    };
    assert_eq!(outline.symbols[0].name, "from_the_editor");
}

fn is_ready(event: &Event) -> bool {
    matches!(event, Event::ProjectReady(_))
}
