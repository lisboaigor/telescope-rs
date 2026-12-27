//! A second UI, the smallest possible: writes each event as a line of JSON.
//!
//! Proves that the core can be used without the TUI, and helps to check the scan:
//! `cargo run -p telescope-rs-core --example dump -- <folder>`

use std::path::PathBuf;

use telescope_rs_core::explorer::{Event, Explorer, Options};
use telescope_rs_core::model::Languages;

fn main() -> Result<(), serde_json::Error> {
    let root = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let (_explorer, events) = Explorer::open(Options {
        root,
        churn_days: 90,
        languages: Languages::default(),
        base: None,
    });
    for event in events {
        println!("{}", serde_json::to_string(&event)?);
        if matches!(event, Event::ProjectReady(_) | Event::ScanFailed(_)) {
            break;
        }
    }
    Ok(())
}
