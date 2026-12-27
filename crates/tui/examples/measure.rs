//! Measures the targets in `docs/architecture.md`: how long a project takes to open and
//! how long each key takes, from the action to the drawn screen.
//! `cargo run --release -p telescope-rs-tui --example measure -- <folder>`

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Size;
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::Languages;
use telescope_rs_core::scan;
use telescope_rs_tui::action::{Action, Direction};
use telescope_rs_tui::app;
use telescope_rs_tui::state::App;
use telescope_rs_tui::view;

fn main() -> Result<(), Box<dyn Error>> {
    let root = std::env::args_os().nth(1).map_or(".".into(), PathBuf::from);
    let start = Instant::now();
    let project = scan::scan(&root, 90, &Languages::default(), |_| {})?;
    println!("open: {:.2?}", start.elapsed());
    println!(
        "{} files, {} modules",
        project.files.len(),
        project.modules.len()
    );

    let size = Size::new(200, 60);
    let app = App {
        size,
        churn_days: 90,
        ..App::default()
    };
    let mut app = app::receive(app, Event::ProjectReady(Arc::new(project))).0;
    let mut terminal = Terminal::new(TestBackend::new(size.width, size.height))?;
    let (up, down) = (Action::Move(Direction::Up), Action::Move(Direction::Down));
    let right = Action::Move(Direction::Right);
    let letters = ['e', 'r', 'r'].map(Action::SearchInput);
    let keys = [
        &[
            down,
            right,
            up,
            Action::ToggleHeat,
            right,
            Action::ToggleHeat,
        ][..],
        &[
            Action::ShowReading,
            Action::Back,
            Action::ShowImpact,
            down,
            Action::Back,
        ],
        &[
            Action::ShowLoose,
            Action::Back,
            Action::ShowLibraries,
            Action::Back,
        ],
        &[
            Action::ShowCoupling,
            Action::Back,
            Action::ShowCycle,
            Action::Back,
        ],
        &[
            Action::Enter,
            down,
            Action::ShowImports,
            up,
            Action::ShowFolders,
            down,
        ],
        &[Action::Zoom(false), Action::Page(true), Action::Zoom(true)],
        &[
            Action::ShowImports,
            Action::Zoom(false),
            Action::Page(false),
        ],
        &[Action::ShowFileColumns, down, Action::StartSearch],
        &letters,
        &[Action::Enter],
    ];
    let mut times = Vec::new();
    for &key in keys.into_iter().flatten() {
        let start = Instant::now();
        app = app::update(app, key).0;
        let updated = start.elapsed();
        terminal.draw(|frame| view::draw(frame, &app))?;
        times.push((start.elapsed(), updated, key));
    }
    times.sort_by_key(|(total, ..)| std::cmp::Reverse(*total));
    for (total, updated, key) in times.iter().take(8) {
        println!("{total:>9.2?} (update {updated:.2?}) {key:?}");
    }
    Ok(())
}
