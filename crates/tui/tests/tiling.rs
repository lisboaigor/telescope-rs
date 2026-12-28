//! The graph and the windows share the screen, and nothing is over anything else.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::{Rect, Size};
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::Languages;
use telescope_rs_core::scan;
use telescope_rs_tui::action::{Action, Direction, Window};
use telescope_rs_tui::app;
use telescope_rs_tui::state::{App, Screen};
use telescope_rs_tui::tiles::Tile;
use telescope_rs_tui::windows;
use telescope_rs_tui::{layout, view};

#[path = "../../core/tests/common/shop.rs"]
mod shop;

const ALL: [Window; 4] = [
    Window::Details,
    Window::Activity,
    Window::Folder,
    Window::Structure,
];
const DIRECTIONS: [Direction; 4] = [
    Direction::Left,
    Direction::Right,
    Direction::Up,
    Direction::Down,
];

/// The contents of a file: the only screen with all the windows.
fn open(size: Size) -> App {
    let root = shop::create();
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let app = App {
        size,
        churn_days: 90,
        ..App::default()
    };
    let app = app::receive(app, Event::ProjectReady(Arc::new(project))).0;
    let app = press(app, &[Action::Enter, Action::Enter, Action::ShowContents]);
    assert!(matches!(app.screen, Screen::Contents { .. }));
    app
}

fn press(app: App, actions: &[Action]) -> App {
    actions
        .iter()
        .fold(app, |app, &action| app::update(app, action).0)
}

/// Chooses `tile`, whatever is chosen now.
fn choose(mut app: App, tile: Tile) -> App {
    for _ in 0..=ALL.len() + 1 {
        if app.windows.chosen == Some(tile) {
            return app;
        }
        app = press(app, &[Action::ChooseWindow]);
    }
    panic!("{tile:?} is not open");
}

fn area(app: &App, tile: Tile) -> Rect {
    let tiles = windows::tiles(app);
    tiles.iter().find(|(other, _)| *other == tile).unwrap().1
}

fn draw(app: &App) {
    let mut terminal = Terminal::new(TestBackend::new(app.size.width, app.size.height)).unwrap();
    terminal.draw(|frame| view::draw(frame, app)).unwrap();
}

/// The tiles stay on the desk, overlap nothing, and leave only the lines between them empty.
fn assert_tidy(app: &App) {
    let desk = layout::desk(app.size);
    let tiles = windows::tiles(app);
    for (index, (tile, area)) in tiles.iter().enumerate() {
        assert_eq!(desk.intersection(*area), *area, "{tile:?}");
        let least = if *tile == Tile::Stage {
            (44, 16)
        } else {
            (layout::LIST_WIDTH, 5)
        };
        assert!(area.width >= least.0 && area.height >= least.1, "{tiles:?}");
        for (other, other_area) in &tiles[index + 1..] {
            // Not even touching: there is an empty cell between two of them.
            let apart = Rect::new(area.x, area.y, area.width + 1, area.height + 1);
            let other_apart = Rect::new(
                other_area.x,
                other_area.y,
                other_area.width + 1,
                other_area.height + 1,
            );
            assert!(!apart.intersects(other_apart), "{tile:?} and {other:?}");
        }
    }
    // With the empty cell after each one, they fill the desk and one more row and column.
    let cells = |area: Rect| (u32::from(area.width) + 1) * (u32::from(area.height) + 1);
    let filled: u32 = tiles.iter().map(|&(_, area)| cells(area)).sum();
    assert_eq!(filled, cells(desk), "{tiles:?}");
    assert_eq!(windows::stage(app), area(app, Tile::Stage));
}

const DETAILS: Tile = Tile::Window(Window::Details);
const ACTIVITY: Tile = Tile::Window(Window::Activity);
const FOLDER: Tile = Tile::Window(Window::Folder);
const STRUCTURE: Tile = Tile::Window(Window::Structure);

#[test]
fn every_arrangement_is_tidy_at_every_size() {
    for (width, height) in [(100, 30), (110, 32), (130, 36), (150, 42), (200, 60)] {
        let start = open(Size::new(width, height));
        let toggles = ALL.map(Action::ToggleWindow);
        for start in [start.clone(), press(start, &toggles)] {
            assert_tidy(&start);
            let count = windows::tiles(&start).len();
            // The graph alone has nowhere to go.
            if count == 1 {
                continue;
            }
            for (tile, _) in windows::tiles(&start) {
                let chosen = choose(start.clone(), tile);
                for first in DIRECTIONS {
                    for second in DIRECTIONS {
                        let actions = [
                            Action::PushWindow(first),
                            Action::TurnWindow,
                            Action::PushWindow(second),
                            Action::PushWindow(second),
                            Action::ResizeWindow(first),
                        ];
                        let mut app = chosen.clone();
                        for action in actions {
                            app = press(app, &[action]);
                            assert_tidy(&app);
                            assert_eq!(windows::tiles(&app).len(), count, "{action:?}");
                        }
                        draw(&app);
                    }
                }
            }
        }
    }
}

#[test]
fn a_window_goes_to_each_side() {
    let app = open(Size::new(150, 42));
    let desk = layout::desk(app.size);
    let push = |tile, directions: &[Direction]| {
        let actions: Vec<_> = directions.iter().copied().map(Action::PushWindow).collect();
        area(&press(choose(app.clone(), tile), &actions), tile)
    };
    use Direction::{Down, Left, Up};
    let bottom = push(ACTIVITY, &[Down]);
    assert_eq!(
        (bottom.x, bottom.width, bottom.bottom()),
        (0, desk.width, desk.bottom())
    );
    let top = push(DETAILS, &[Up]);
    assert_eq!((top.x, top.y, top.width), (0, desk.y, desk.width));
    let left = push(DETAILS, &[Left; 4]);
    assert_eq!((left.x, left.height), (0, desk.height));
    let graph = push(Tile::Stage, &[Left]);
    assert_eq!((graph.x, graph.height), (0, desk.height));
}

#[test]
fn arrows_choose_the_tile_that_is_there() {
    let app = choose(open(Size::new(150, 42)), DETAILS);
    use Direction::{Down, Left, Right, Up};
    for (directions, expected) in [
        (&[Down][..], STRUCTURE),
        (&[Down, Down], ACTIVITY),
        (&[Down, Down, Down], ACTIVITY),
        (&[Down, Up], DETAILS),
        (&[Left], Tile::Stage),
        (&[Left, Left], FOLDER),
        (&[Left, Left, Right], Tile::Stage),
    ] {
        let actions: Vec<_> = directions.iter().copied().map(Action::Move).collect();
        let moved = press(app.clone(), &actions);
        assert_eq!(moved.windows.chosen, Some(expected), "{directions:?}");
        // They reach neither the graph nor the places.
        assert_eq!(moved.screen, app.screen);
        assert_eq!(windows::tiles(&moved), windows::tiles(&app));
    }
    assert_eq!(press(app, &[Action::Back]).windows.chosen, None);
}

#[test]
fn the_graph_gets_the_room_of_what_is_hidden() {
    let app = open(Size::new(150, 42));
    let stage = windows::stage(&app);
    let toggle = Action::ToggleWindow(Window::Folder);
    let without_list = press(app.clone(), &[toggle]);
    assert!(windows::stage(&without_list).width > stage.width);
    // And the window comes back to its place.
    let back = press(without_list, &[toggle]);
    assert_eq!(windows::tiles(&back), windows::tiles(&app));
    let alone = press(app, &ALL.map(Action::ToggleWindow));
    assert_eq!(windows::stage(&alone), layout::desk(alone.size));
    let nothing = press(alone, &[Action::ChooseWindow]);
    assert!(nothing.windows.chosen.is_none() && nothing.notice.is_some());
}

#[test]
fn a_window_takes_the_place_of_another_without_room() {
    let app = open(Size::new(100, 30));
    let app = press(app, &[Action::ToggleWindow(Window::Structure)]);
    assert!(windows::is_shown(&app, Window::Structure));
    assert!(windows::is_shown(&app, Window::Folder));
    // Three columns do not fit with one more beside them.
    let app = press(
        choose(app, STRUCTURE),
        &[
            Action::PushWindow(Direction::Left),
            Action::Enter,
            Action::ToggleWindow(Window::Details),
        ],
    );
    assert_tidy(&app);
    assert!(windows::is_shown(&app, Window::Details));
    let count = windows::tiles(&app).len();
    assert_eq!(count, 3, "{:?}", windows::tiles(&app));
    assert!(app.notice.unwrap().contains("gave its place"));
}

#[test]
fn sizes_have_limits_and_every_press_can_be_undone() {
    let start = open(Size::new(150, 42));
    for (tile, larger, smaller) in [
        (FOLDER, Direction::Right, Direction::Left),
        (DETAILS, Direction::Right, Direction::Left),
        (DETAILS, Direction::Down, Direction::Up),
        (ACTIVITY, Direction::Down, Direction::Up),
        (Tile::Stage, Direction::Right, Direction::Left),
    ] {
        let start = choose(start.clone(), tile);
        for (there, back) in [(larger, smaller), (smaller, larger)] {
            // To the limit, one press at a time.
            let mut app = start.clone();
            let mut sizes = vec![area(&app, tile).as_size()];
            loop {
                app = press(app, &[Action::ResizeWindow(there)]);
                assert_tidy(&app);
                let size = area(&app, tile).as_size();
                if sizes.last() == Some(&size) {
                    assert!(app.notice.is_some());
                    break;
                }
                sizes.push(size);
                assert!(sizes.len() < 100, "{tile:?} has no limit");
            }
            // Pressing on is not stored: going back takes the same steps.
            app = press(app, &[Action::ResizeWindow(there); 5]);
            while let Some(size) = sizes.pop() {
                assert_eq!(area(&app, tile).as_size(), size, "{tile:?} {there:?}");
                app = press(app, &[Action::ResizeWindow(back)]);
            }
        }
    }
}

#[test]
fn reset_puts_everything_back() {
    let app = open(Size::new(150, 42));
    let changed = press(
        choose(app.clone(), FOLDER),
        &[
            Action::ResizeWindow(Direction::Right),
            Action::PushWindow(Direction::Down),
            Action::ToggleWindow(Window::Structure),
        ],
    );
    assert_ne!(windows::tiles(&changed), windows::tiles(&app));
    let reset = press(changed, &[Action::ResetWindows]);
    assert_eq!(windows::tiles(&reset), windows::tiles(&app));
}
