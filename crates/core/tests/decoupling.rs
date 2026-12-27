//! The core must not know the UI (ADR 0001), and no crate has a cycle between its files.

use std::path::Path;

use telescope_rs_core::model::Languages;
use telescope_rs_core::{query, scan};

#[test]
fn core_does_not_depend_on_any_ui() {
    let manifest = include_str!("../Cargo.toml");
    for forbidden in [
        "ratatui",
        "crossterm",
        "clap",
        "telescope-rs-tui",
        "telescope-rs-editor",
    ] {
        let used = manifest
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .any(|line| line.trim_start().starts_with(forbidden));
        assert!(!used, "crates/core depends on {forbidden}");
    }
}

/// A module and what is inside of it may use each other. Different subjects may not.
#[test]
fn files_do_not_depend_on_each_other() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let cycles: Vec<Vec<_>> = query::file_cycles(&project)
        .into_iter()
        .map(|cycle| {
            let files = cycle.into_iter();
            files
                .map(|file| project.files[file.0 as usize].path.display().to_string())
                .collect()
        })
        .collect();
    assert!(cycles.is_empty(), "cycles between files: {cycles:#?}");
}
