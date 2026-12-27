//! The map and the module screen, over real scans of small projects.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Size;
use ratatui::style::Style;
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::{ImportGraph, Languages, Module, Project};
use telescope_rs_core::scan;
use telescope_rs_tui::action::{Action, Direction};
use telescope_rs_tui::app::{self};
use telescope_rs_tui::board::Item;
use telescope_rs_tui::canvas::Point;
use telescope_rs_tui::graph;
use telescope_rs_tui::layout::Layout;
use telescope_rs_tui::layout::Zoom;
use telescope_rs_tui::state::{App, Effect, Screen};
use telescope_rs_tui::{names, scroll, theme, view, windows};

#[path = "../../core/tests/common/shop.rs"]
mod shop;

const SIZE: Size = Size::new(150, 42);

/// `name` must be unique: the tests run at the same time.
fn create(name: &str, files: &[(String, String)]) -> PathBuf {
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

/// A project with one module per entry: its name and the modules it imports.
fn modules(name: &str, modules: &[(&str, &[&str])]) -> PathBuf {
    let files: Vec<_> = modules
        .iter()
        .map(|(module, uses)| {
            let imports: String = uses
                .iter()
                .map(|used| format!("import '../{used}/index';\n"))
                .collect();
            (format!("src/{module}/index.ts"), imports)
        })
        .collect();
    create(name, &files)
}

fn read(root: &Path) -> Arc<Project> {
    Arc::new(scan::scan(root, 90, &Languages::default(), |_| {}).unwrap())
}

fn open(root: &Path) -> App {
    let app = App {
        size: SIZE,
        churn_days: 90,
        ..App::default()
    };
    app::receive(app, Event::ProjectReady(read(root))).0
}

fn shop() -> App {
    open(&shop::create())
}

fn press(app: App, actions: &[Action]) -> App {
    actions
        .iter()
        .fold(app, |app, &action| app::update(app, action).0)
}

fn focus(app: &App) -> String {
    let project = app.project.as_ref().unwrap();
    names::item(
        project,
        match app.screen {
            Screen::Map { module } => Item::Module(module),
            Screen::Module { focus, .. } => focus,
            _ => panic!("no box in focus"),
        },
    )
}

fn draw(app: &App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(app.size.width, app.size.height)).unwrap();
    terminal.draw(|frame| view::draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..app.size.height)
        .map(|y| {
            (0..app.size.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}

fn assert_shows(app: &App, text: &str) {
    let screen = draw(app);
    assert!(
        screen.iter().any(|row| row.contains(text)),
        "“{text}” is not on the screen:\n{}",
        screen.join("\n")
    );
}

const UP: Action = Action::Move(Direction::Up);
const DOWN: Action = Action::Move(Direction::Down);
const LEFT: Action = Action::Move(Direction::Left);
const RIGHT: Action = Action::Move(Direction::Right);

#[test]
fn the_map_shows_layers_and_the_links_of_the_focus() {
    let app = press(shop(), &[UP, UP]);
    assert_eq!(focus(&app), "checkout");
    for text in [
        "Entries",
        "Base",
        "   checkout   ",
        "▼ uses 1",
        "3 modules · 6 files",
    ] {
        assert_shows(&app, text);
    }
    assert_shows(&app, "▼ Uses (2)");
    assert_shows(&app, "▲ Used by (0)");

    let app = press(app, &[DOWN, DOWN]);
    assert_eq!(focus(&app), "core");
    assert_shows(&app, "▲ used 1");
    // Below the last layer there is nothing.
    assert_eq!(focus(&press(app, &[DOWN])), "core");
}

#[test]
fn enter_goes_into_a_module_and_back_returns() {
    let map = press(shop(), &[UP, UP]);
    let module = press(map.clone(), &[Action::Enter]);
    assert_eq!(focus(&module), "cart/");
    for text in [
        "Module: checkout",
        "Used by",
        "none",
        "cart/",
        "flow/",
        "▲ used 1",
    ] {
        assert_shows(&module, text);
    }

    let neighbor = press(module.clone(), &[DOWN]);
    assert_eq!(focus(&neighbor), "catalog");
    let inside = press(neighbor.clone(), &[Action::Enter]);
    assert_shows(&inside, "Module: catalog");
    assert_eq!(press(inside, &[Action::Back]).screen, neighbor.screen);

    let returned = press(module, &[Action::Back]);
    assert_eq!(returned.screen, map.screen);
    // On the first screen, going back does nothing.
    assert_eq!(press(returned, &[Action::Back]).screen, map.screen);
}

#[test]
fn cycles_are_marked_with_a_symbol() {
    let root = modules("ui-cycle", &[("a", &["b"]), ("b", &["a", "c"]), ("c", &[])]);
    let app = open(&root);
    assert_eq!(focus(&app), "b");
    for text in ["a ⇄", "b ⇄", "⇄ cycle 2", "▼ uses 1"] {
        assert_shows(&app, text);
    }
}

#[test]
fn wide_layers_take_several_rows() {
    let names: Vec<String> = (0..12).map(|index| format!("m{index:02}")).collect();
    let mut list: Vec<(&str, &[&str])> = names
        .iter()
        .map(|name| (name.as_str(), &["z"][..]))
        .collect();
    list.push(("z", &[]));
    let app = open(&modules("ui-wide", &list));
    assert_eq!(focus(&app), "z");
    for name in &names {
        assert_shows(&app, &format!("     {name}      "));
    }

    // Five boxes per row: up from `z` is the unfinished third row, then the second.
    let last_row = press(app, &[UP]);
    assert_eq!(focus(&last_row), "m11");
    assert_eq!(focus(&press(last_row.clone(), &[UP])), "m06");
    // Sideways, the layer is one sequence, across rows and around the ends.
    assert_eq!(focus(&press(last_row.clone(), &[RIGHT])), "m00");
    assert_eq!(focus(&press(last_row.clone(), &[LEFT, LEFT])), "m09");
    assert_eq!(focus(&press(last_row, &[RIGHT, LEFT])), "m11");
}

#[test]
fn tall_maps_scroll_with_the_focus() {
    // Three in each layer, and two layers do not fit in the same row.
    let name = |layer: usize, column: usize| format!("m{layer:02}{column}");
    let modules: Vec<(String, Vec<String>)> = (0..12)
        .flat_map(|layer| (0..3).map(move |column| (layer, column)))
        .map(|(layer, column)| {
            let below = (0..3).map(|column| name(layer + 1, column));
            (name(layer, column), below.filter(|_| layer < 11).collect())
        })
        .collect();
    let uses: Vec<Vec<&str>> = modules
        .iter()
        .map(|(_, uses)| uses.iter().map(String::as_str).collect())
        .collect();
    let list: Vec<(&str, &[&str])> = modules
        .iter()
        .zip(&uses)
        .map(|((name, _), uses)| (name.as_str(), uses.as_slice()))
        .collect();
    let mut app = open(&self::modules("ui-tall", &list));
    app = press(app, &[UP; 12]);
    assert!(focus(&app).starts_with("m00"));
    assert_shows(&app, "↓ more");
    let column = focus(&app).split_off(3);
    for layer in 0..12 {
        let name = format!("m{layer:02}{column}");
        assert_eq!(focus(&app), name);
        assert_shows(&app, &format!("     {name}     "));
        app = press(app, &[DOWN]);
    }
    assert_shows(&app, "↑ more");
}

#[test]
fn narrow_layers_share_a_row_when_they_do_not_fit() {
    let names: Vec<String> = (0..9).map(|index| format!("m{index:02}")).collect();
    let uses: Vec<Vec<&str>> = (0..9)
        .map(|index| names[index + 1..].iter().map(String::as_str).collect())
        .collect();
    let list: Vec<(&str, &[&str])> = names
        .iter()
        .zip(&uses)
        .map(|(name, uses)| (name.as_str(), uses.as_slice()))
        .collect();
    let app = open(&modules("ui-shared-rows", &list));
    // One below the other they do not fit in 42 rows; now nothing needs to scroll.
    for text in ["Entries", "2–6/9", "7–8/9", "Base", "›"] {
        assert_shows(&app, text);
    }
    for name in &names {
        assert_shows(&app, &format!("     {name}      "));
    }
    let hides = |row: &String| row.contains("↑ more") || row.contains("↓ more");
    assert!(!draw(&app).iter().any(hides));
    // The arrows go to every box, also from one layer to the other in the same row.
    let mut reached = BTreeSet::from([focus(&app)]);
    let mut left = vec![app.clone()];
    while let Some(app) = left.pop() {
        for direction in [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ] {
            let next = press(app.clone(), &[Action::Move(direction)]);
            if reached.insert(focus(&next)) {
                left.push(next);
            }
        }
    }
    assert_eq!(reached, names.iter().cloned().collect());
    // With room, each one has its own row again.
    let tall = App {
        size: Size::new(130, 90),
        ..app
    };
    assert_shows(&tall, "2 of 9");
    assert!(draw(&tall).iter().all(|row| !row.contains('›')));
}

/// Layers of several widths, with links that skip layers, and a cycle.
fn tangled(name: &str) -> PathBuf {
    modules(
        name,
        &[
            ("a1", &["b1", "b2", "c1", "e1"]),
            ("a2", &["b2", "b3", "d1", "d2"]),
            ("a3", &["b4", "b5", "b6", "e1"]),
            ("b1", &["c1", "d1"]),
            ("b2", &["c2", "e1"]),
            ("b3", &["c1", "c2"]),
            ("b4", &["d2"]),
            ("b5", &["c2"]),
            ("b6", &["c1", "e1"]),
            ("c1", &["c2", "d1"]),
            ("c2", &["c1", "d2"]),
            ("d1", &["e1"]),
            ("d2", &["e1"]),
            ("e1", &[]),
            // A layer with several rows, and a cycle that spreads over them.
            ("w1", &["w2", "e1"]),
            ("w2", &["w3"]),
            ("w3", &["w4"]),
            ("w4", &["w5"]),
            ("w5", &["w6"]),
            ("w6", &["w7"]),
            ("w7", &["w8"]),
            ("w8", &["w1", "d1"]),
        ],
    )
}

#[test]
fn lines_reach_every_linked_box_and_run_over_none() {
    let mut app = open(&tangled("ui-lines"));
    let project = app.project.clone().unwrap();
    let sizes = [(100, 30), (129, 34), (130, 42), (200, 60)];
    let zooms = [Zoom::Far, Zoom::Normal, Zoom::Near];
    for ((width, height), zoom) in sizes
        .into_iter()
        .flat_map(|size| zooms.map(|zoom| (size, zoom)))
    {
        app.size = Size::new(width, height);
        for module in &project.modules {
            for screen in [
                Screen::Map { module: module.id },
                Screen::Module {
                    module: project.modules[0].id,
                    focus: Item::Module(module.id),
                },
            ] {
                let board = graph::board_of(&project, &screen).unwrap();
                app.screen = screen.clone();
                let stage = windows::stage(&app).as_size();
                let layout = graph::place(&project, &board, stage, zoom);
                let lines = view::boxes::route(&board, &layout, &theme::NEON);
                for placed in &layout.boxes {
                    let near = |y: u16| {
                        let mut columns = placed.area.x..placed.area.right();
                        columns.any(|x| lines.cells.contains_key(&Point { x, y }))
                    };
                    let is_linked = board.relations.contains_key(&placed.item);
                    let is_reached =
                        near(placed.area.y.wrapping_sub(1)) || near(placed.area.bottom());
                    assert!(
                        is_reached || !is_linked,
                        "{placed:?} in {screen:?} at {width}×{height}"
                    );
                }
                for point in lines.cells.keys() {
                    let over = layout
                        .boxes
                        .iter()
                        .find(|placed| placed.area.contains((point.x, point.y).into()));
                    assert_eq!(over, None, "{point:?} in {screen:?} at {width}×{height}");
                    assert!(point.x > 7 && point.x < layout.width, "{point:?}");
                    assert!(point.y < layout.height, "{point:?}");
                }
            }
        }
    }
}

/// Places on the map with the focus on each module, at a size and a zoom.
fn layouts(app: &mut App, size: Size, zoom: Zoom) -> Vec<Layout> {
    let project = app.project.clone().unwrap();
    app.size = size;
    let modules = project.modules.iter();
    let layout = |module: &Module| {
        app.screen = Screen::Map { module: module.id };
        let board = graph::board_of(&project, &app.screen).unwrap();
        graph::place(&project, &board, windows::stage(app).as_size(), zoom)
    };
    modules.map(layout).collect()
}

#[test]
fn boxes_line_up_and_do_not_move_with_the_focus() {
    let mut app = open(&tangled("ui-columns"));
    for size in [Size::new(100, 30), Size::new(150, 42), Size::new(200, 60)] {
        for zoom in [Zoom::Far, Zoom::Normal, Zoom::Near] {
            let layouts = layouts(&mut app, size, zoom);
            assert!(layouts.iter().all(|layout| *layout == layouts[0]));
            // All the bands share the columns, with room for a line between them.
            let boxes = &layouts[0].boxes;
            let columns: BTreeSet<u16> = boxes.iter().map(|placed| placed.center()).collect();
            let columns: Vec<_> = columns.into_iter().collect();
            let width = boxes.iter().map(|placed| placed.area.width).max().unwrap();
            let step = columns[1] - columns[0];
            assert!(step >= width + 3, "{columns:?}");
            assert!(columns.windows(2).all(|pair| pair[1] - pair[0] == step));
        }
    }
}

#[test]
fn one_trunk_on_each_side_reaches_every_row() {
    // `z` is used from three layers above it, and uses nothing.
    let root = modules(
        "ui-trunk",
        &[
            ("a", &["b", "z"]),
            ("b", &["c", "z"]),
            ("c", &["z"]),
            ("z", &[]),
        ],
    );
    let app = press(open(&root), &[DOWN, DOWN]);
    let project = app.project.clone().unwrap();
    let board = graph::board_of(&project, &app.screen).unwrap();
    assert_eq!(focus(&app), "z");
    let stage = windows::stage(&app).as_size();
    let layout = graph::place(&project, &board, stage, Zoom::Normal);
    let lines = view::boxes::route(&board, &layout, &theme::NEON);
    let middle = layout.find(board.focus).unwrap().center();
    let columns: BTreeSet<u16> = lines
        .cells
        .iter()
        .filter(|(_, (stroke, _))| stroke.0 & 0b11 == 0b11)
        .map(|(point, _)| point.x)
        .collect();
    let trunks = columns.iter().filter(|&&x| x != middle).count();
    assert_eq!(trunks, 1, "{columns:?}");
}

#[test]
fn no_card_is_cut_where_the_drawing_starts() {
    let mut app = open(&tangled("ui-starts"));
    let project = app.project.clone().unwrap();
    for size in [Size::new(100, 30), Size::new(150, 42), Size::new(130, 34)] {
        for zoom in [Zoom::Far, Zoom::Normal, Zoom::Near] {
            let layouts = layouts(&mut app, size, zoom);
            app.zoom = zoom;
            for (module, layout) in project.modules.iter().zip(&layouts) {
                app.screen = Screen::Map { module: module.id };
                let extent = scroll::extent(&app).unwrap();
                let end = extent.moved(0, i32::MAX / 2);
                for top in [extent.top(0), extent.top(end)] {
                    let mut boxes = layout.boxes.iter();
                    let cut =
                        boxes.find(|placed| (placed.area.y..placed.area.bottom()).contains(&top));
                    assert_eq!(cut, None, "{top} at {size} and {zoom:?}");
                }
                // The end is really the end.
                assert!(extent.top(end) + extent.visible >= layout.height);
                // The focus is whole.
                let area = layout.find(Item::Module(module.id)).unwrap().area;
                let start = extent.top(0);
                assert!(area.y >= start && area.bottom() <= start + extent.visible);
            }
        }
    }
}

#[test]
fn links_of_different_kinds_share_a_neutral_stretch() {
    // `b` is in a cycle with `a`, beside it, and uses `c`, below both.
    let root = modules(
        "ui-shared",
        &[("a", &["b"]), ("b", &["a", "c"]), ("c", &[])],
    );
    let app = open(&root);
    assert_eq!(focus(&app), "b");
    let project = app.project.clone().unwrap();
    let styles = |app: &App| -> Vec<_> {
        let board = graph::board_of(&project, &app.screen).unwrap();
        let layout = graph::place(&project, &board, windows::stage(app).as_size(), app.zoom);
        let cells = view::boxes::route(&board, &layout, &theme::NEON).cells;
        cells.into_values().map(|(_, style)| style).collect()
    };
    let own = |color| Style::new().fg(color);
    let of_both = styles(&app);
    for style in [own(theme::NEON.cycle), own(theme::NEON.outgoing)] {
        assert!(of_both.contains(&style), "{style:?}");
    }
    // `c` has a single kind of link: nothing to share.
    assert!(!styles(&press(app, &[DOWN])).contains(&own(theme::NEON.soft)));
}

#[test]
fn the_links_of_the_focus_are_brought_into_sight() {
    // More users than fit above `hub`, and one module below it.
    let names: Vec<String> = (0..40).map(|index| format!("m{index:02}")).collect();
    let mut list: Vec<(&str, &[&str])> = names
        .iter()
        .map(|name| (name.as_str(), &["hub"][..]))
        .collect();
    list.extend([("hub", &["low"][..]), ("low", &[])]);
    let app = open(&modules("ui-sight", &list));
    assert_eq!(focus(&app), "hub");
    // All of them are linked in the same way, so they start as one.
    for text in ["40 modules", "▲ used 40"] {
        assert_shows(&app, text);
    }
    let closed = press(app.clone(), &[UP]);
    for text in ["─ Group ─", "enter opens", "  m00 "] {
        assert_shows(&closed, text);
    }
    let opened = press(closed.clone(), &[Action::Enter]);
    assert_eq!(focus(&opened), "m00");
    assert_shows(&opened, "─ Module ─");
    let again = press(opened.clone(), &[RIGHT, Action::Back]);
    assert_eq!(
        (&again.screen, &again.group),
        (&closed.screen, &closed.group)
    );

    let app = App {
        screen: app.screen,
        group: None,
        ..opened
    };
    for text in [
        "     hub      ",
        "     low      ",
        "     m39      ",
        "     m20      ",
    ] {
        assert_shows(&app, text);
    }
}

#[test]
fn every_size_draws() {
    let map = open(&tangled("ui-sizes"));
    let screens = [App::default(), map.clone(), press(map, &[Action::Enter])];
    for app in screens {
        for width in [0, 1, 40, 99, 100, 101, 129, 130, 131, 150, 300] {
            for height in [0, 1, 2, 29, 30, 31, 42, 90] {
                let app = App {
                    size: Size::new(width, height),
                    ..app.clone()
                };
                for heat in [false, true] {
                    draw(&App {
                        heat,
                        ..app.clone()
                    });
                }
                press(app, &[UP, DOWN, LEFT, RIGHT]);
            }
        }
    }
    let small = App {
        size: Size::new(80, 24),
        ..App::default()
    };
    assert_shows(&small, "Now:    80 × 24");
    assert_shows(&small, "Needed: 100 × 30");
}

#[test]
fn a_new_scan_keeps_the_place() {
    let root = modules("ui-rescan", &[("b", &["c"]), ("c", &[]), ("d", &["c"])]);
    let map = open(&root);
    assert_eq!(focus(&map), "c");
    let inside = press(map, &[Action::Enter]);

    let (asking, effects) = app::update(inside, Action::Rescan);
    assert!(effects.contains(&Effect::Rescan));
    // `a` comes first, so every id moves.
    fs::create_dir_all(root.join("src/a")).unwrap();
    fs::write(root.join("src/a/index.ts"), "import '../c/index';").unwrap();
    let app = app::receive(asking, Event::ProjectReady(read(&root))).0;
    assert_shows(&app, "Module: c");
    assert_eq!(focus(&press(app.clone(), &[Action::Back])), "c");

    // Without the module, back to the map.
    fs::remove_dir_all(root.join("src/c")).unwrap();
    let app = app::receive(app, Event::ProjectReady(read(&root))).0;
    assert!(matches!(app.screen, Screen::Map { .. }));
    assert!(app.history.is_empty());
}

#[test]
fn a_failed_scan_is_shown() {
    let app = App {
        size: SIZE,
        ..App::default()
    };
    let failed = Event::ScanFailed("/x is not a folder".into());
    assert_shows(&app::receive(app, failed.clone()).0, "/x is not a folder");

    // With a project open, it stays and the message goes to the footer.
    let app = app::receive(shop(), failed).0;
    assert_shows(&app, "the scan failed: /x is not a folder");
    assert_shows(&app, "Module map");
}

#[test]
fn heat_shows_changes() {
    let app = press(shop(), &[Action::ToggleHeat]);
    assert_shows(&app, "Module map · heat");
    assert_shows(&app, "change");
}

#[test]
fn the_links_say_how_strong_they_are_and_how_far_they_go() {
    // `far` uses `near`, which uses `focus` a lot; `weak` uses it once.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ui-strength");
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("focus/x.ts", "export const x = 1;");
    write("weak/a.ts", "import { x } from '../focus/x';");
    write("far/a.ts", "import '../near/a0';");
    for index in 0..12 {
        let text = "import { x } from '../focus/x';";
        write(&format!("near/a{index}.ts"), text);
    }
    write("telescope-rs.toml", "layers = [\"Apps\", \"A long name\"]");
    let app = open(&root);
    let app = App {
        screen: Screen::Map {
            module: module_named(&app, "focus"),
        },
        ..app
    };
    for text in [
        "┃",
        "┄",
        "▲ used 12",
        "▲▲ indirect",
        " Apps ",
        "A long…",
        "Base",
    ] {
        assert_shows(&app, text);
    }
    let folder = press(app, &[Action::Enter, Action::Enter]);
    assert!(matches!(folder.screen, Screen::Folders { .. }));
    // Alone in its folder: everything that uses it is somewhere else.
    assert_shows(&folder, "outside ▲ 13 · g shows");
}

fn module_named(app: &App, name: &str) -> telescope_rs_core::model::ModuleId {
    let project = app.project.as_ref().unwrap();
    let mut modules = project.modules.iter();
    modules.find(|module| module.name == name).unwrap().id
}

#[test]
fn the_whole_project_takes_the_place_of_its_draft_without_moving_the_user() {
    let root = shop::create();
    let whole = read(&root);
    let mut draft = (*whole).clone();
    draft.imports = ImportGraph::without_imports(draft.files.len());
    let app = App {
        size: SIZE,
        churn_days: 90,
        ..App::default()
    };
    let app = app::receive(app, Event::ProjectDraft(Arc::new(draft))).0;
    assert_shows(&app, "reading the imports…");
    let app = press(app, &[Action::Enter]);
    let screen = app.screen.clone();
    let app = app::receive(app, Event::ProjectReady(whole)).0;
    assert_eq!(app.screen, screen);
    assert!(!draw(&app).join("\n").contains("reading the imports…"));
}
