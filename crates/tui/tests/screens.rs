//! The levels of a project, over real scans of small projects.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::{Position, Size};
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::{ImportGraph, Languages, Project};
use telescope_rs_core::scan;
use telescope_rs_tui::action::{Action, Direction};
use telescope_rs_tui::app::{self};
use telescope_rs_tui::state::{App, ColumnFocus, Effect, Screen};
use telescope_rs_tui::{axis, names, scroll, selection, view};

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

/// The open level and what is in focus in it.
fn place(app: &App) -> [String; 2] {
    let axis = axis::axis(app).unwrap();
    let levels = app.levels.as_ref().unwrap();
    [axis.open, axis.focus].map(|level| names::level(levels, level))
}

fn focus(app: &App) -> String {
    let [_, focus] = place(app);
    focus
}

/// What the keys act on.
fn subject(app: &App) -> String {
    let levels = app.levels.as_ref().unwrap();
    names::level(levels, selection::subject(app).unwrap())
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
fn a_level_shows_the_focus_between_who_uses_it_and_what_it_uses() {
    let app = shop();
    // Two of them have the most links: the first one.
    assert_eq!(place(&app), ["shop-ts", "checkout"]);
    let app = press(app, &[DOWN, DOWN]);
    assert_eq!(focus(&app), "core");
    for text in [
        "3 modules · 6 files",
        "▲ Who uses it (2)",
        "Inside of shop-ts (3)",
        "▼ What it uses (0)",
        "▲ checkout",
        "▶ core",
        "module · 1 file · ",
        "▲ used by 2 (2 imports)",
    ] {
        assert_shows(&app, text);
    }
    // Who uses comes above who is used, and there is nothing below the last one.
    assert_eq!(focus(&press(app.clone(), &[DOWN])), "core");
    let catalog = press(app.clone(), &[UP]);
    assert_eq!(focus(&catalog), "catalog");
    assert_shows(&catalog, "▼ core");
    assert_shows(&catalog, "▲ checkout");
    assert_eq!(focus(&press(catalog, &[UP])), "checkout");
    // On the side without links there is nothing to choose.
    let same = press(app.clone(), &[RIGHT]);
    assert_eq!(same.screen, app.screen);
    assert_shows(&same, "it uses nothing of the project");
}

#[test]
fn enter_goes_in_and_esc_goes_out() {
    let map = shop();
    assert_eq!(focus(&map), "checkout");
    let module = press(map.clone(), &[Action::Enter]);
    assert_eq!(place(&module), ["checkout", "cart/"]);
    assert_shows(&module, "outside of here");
    let folder = press(module.clone(), &[Action::Enter]);
    assert_eq!(place(&folder), ["cart/", "cartStore.ts"]);
    assert_shows(&folder, "shop-ts › checkout › cart/");
    let contents = press(folder.clone(), &[Action::Enter]);
    assert!(matches!(contents.screen, Screen::Contents { .. }));
    // Out of the contents, to where it was opened.
    assert_eq!(press(contents, &[Action::Back]).screen, folder.screen);

    let out = press(folder.clone(), &[Action::Back, Action::Back]);
    assert_eq!(out.screen, map.screen);
    let whole = press(out, &[Action::Back]);
    assert_eq!(whole.screen, map.screen);
    assert_shows(&whole, "this is the whole project");
    // Undoing goes back through the steps, and not out.
    let undone = press(folder, &[Action::Undo, Action::Undo]);
    assert_eq!(undone.screen, map.screen);
    assert!(undone.history.is_empty());
}

#[test]
fn a_followed_link_stays_in_sight_until_it_is_dropped() {
    let app = press(shop(), &[DOWN, DOWN, LEFT]);
    // The strongest first; the focus stays, and so does the middle.
    assert_eq!(focus(&app), "core");
    let user = subject(&app);
    assert_ne!(user, "core");
    let other = press(app.clone(), &[DOWN]);
    assert_ne!(subject(&other), user);
    assert_eq!(subject(&press(app.clone(), &[RIGHT])), "core");
    assert_eq!(subject(&press(app.clone(), &[Action::Back])), "core");

    let checkout = if user == "checkout" { app } else { other };
    // The same direction again follows, like Enter.
    let followed = press(checkout.clone(), &[LEFT]);
    assert_eq!(followed.screen, press(checkout, &[Action::Enter]).screen);
    assert_eq!(focus(&followed), "checkout");
    assert_shows(&followed, "▲ who uses core ✕");
    // Inside, the focus is on the part with the link, which says how many it has.
    let inside = press(followed.clone(), &[Action::Enter]);
    assert_eq!(place(&inside), ["checkout", "cart/"]);
    assert_shows(&inside, "● 1");
    let file = press(inside, &[Action::Enter]);
    assert_eq!(focus(&file), "cartStore.ts");
    assert_shows(&file, "● 1");

    let whole = press(file, &[Action::Back, Action::Back, Action::Back]);
    assert!(!draw(&whole).join("\n").contains("who uses core"));
    let undone = press(followed, &[Action::Undo]);
    assert_eq!(subject(&undone), "checkout");
}

#[test]
fn cycles_are_marked_with_a_symbol() {
    let root = modules("ui-cycle", &[("a", &["b"]), ("b", &["a", "c"]), ("c", &[])]);
    let app = open(&root);
    assert_eq!(focus(&app), "b");
    for text in ["⇄ a ⇄", "▶ b ⇄", "▼ c "] {
        assert_shows(&app, text);
    }
}

#[test]
fn a_long_level_follows_the_focus_and_can_be_looked_around() {
    let names: Vec<String> = (0..60).map(|index| format!("f{index:02}.ts")).collect();
    let file = |name: &String| (format!("src/many/{name}"), "import './z';".to_owned());
    let mut files: Vec<_> = names.iter().map(file).collect();
    files.push(("src/many/z.ts".into(), String::new()));
    let app = press(open(&create("ui-long", &files)), &[Action::Enter]);
    assert_eq!(focus(&app), "z.ts");
    assert_shows(&app, "▲ Who uses it (60)");
    assert_shows(&press(app.clone(), &[UP; 9]), "┄ used by what is above ┄");
    assert_shows(&app, "↑ ");
    let mut app = press(app, &[UP]);
    for name in names.iter().rev() {
        assert_eq!(focus(&app), *name);
        assert_shows(&app, &format!("▶ {name}"));
        app = press(app, &[UP]);
    }
    assert_shows(&app, "↓ ");

    let looking = press(app.clone(), &[Action::Page(true)]);
    assert_eq!(looking.screen, app.screen);
    assert!(!draw(&looking).join("\n").contains("▶ f00.ts"));
    // The lists still say what the focus uses, and moving it brings it back.
    assert_shows(&looking, "z.ts");
    assert_shows(&press(looking, &[DOWN]), "▶ f01.ts");

    // The wheel over a side goes there and walks through it.
    let hub = press(app, &[Action::Edge(true)]);
    let column = axis::axis(&hub).unwrap().columns[2].area;
    let pointer = Position::new(column.x + 2, column.y);
    let there = press(hub.clone(), &[Action::Wheel(pointer, true)]);
    assert_eq!(
        selection::on_level(&there).unwrap().2,
        ColumnFocus::Right(0)
    );
    assert_eq!(scroll::extent(&there), scroll::extent(&hub));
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
fn lines_reach_every_linked_row_and_run_over_none() {
    let mut app = open(&tangled("ui-lines"));
    let levels = app.levels.clone().unwrap();
    let open = axis::axis(&app).unwrap().open;
    for (width, height) in [(100, 30), (129, 34), (150, 42), (200, 60)] {
        app.size = Size::new(width, height);
        for focus in levels.order(open).all() {
            app.screen = Screen::Level {
                focus,
                at: ColumnFocus::Middle,
                pin: None,
            };
            let axis = axis::axis(&app).unwrap();
            let rows: Vec<Vec<char>> = draw(&app).iter().map(|row| row.chars().collect()).collect();
            let [left, middle, right] = axis.columns.each_ref();
            assert!(left.area.right() < middle.area.x && middle.area.right() < right.area.x);
            for (column, x) in [(left, left.area.right()), (right, right.area.x - 1)] {
                for (y, row) in column.visible() {
                    let cell = rows[usize::from(y)][usize::from(x)];
                    let is_linked = matches!(row, axis::Row::Linked(_));
                    // A dot of the grid is the space behind everything.
                    let is_empty = matches!(cell, ' ' | '·');
                    assert_eq!(is_linked, !is_empty, "{row:?} at {width}×{height}");
                }
            }
            // The first cell of a row is only for its marks.
            for (y, _) in middle.visible() {
                let cell = rows[usize::from(y)][usize::from(middle.area.x)];
                assert!(
                    matches!(cell, ' ' | '·' | '┄'),
                    "{cell} at {width}×{height}"
                );
            }
        }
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
    assert_eq!(place(&app), ["c", "index.ts"]);
    assert_eq!(focus(&press(app.clone(), &[Action::Undo])), "c");

    // Without the module, back to the whole project.
    fs::remove_dir_all(root.join("src/c")).unwrap();
    let app = app::receive(app, Event::ProjectReady(read(&root))).0;
    assert_eq!(place(&app)[0], "ui-rescan");
    assert_eq!(app.history, []);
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
    assert_shows(&app, "Map");
}

#[test]
fn heat_shows_changes() {
    let app = press(shop(), &[Action::ToggleHeat]);
    assert_shows(&app, "Map · heat");
    assert_shows(&app, "0 changes");
}

#[test]
fn the_links_say_how_strong_they_are_and_the_layers_have_their_names() {
    let import = "import { x } from '../focus/x';".to_owned();
    let mut files = vec![
        ("focus/x.ts".into(), "export const x = 1;".into()),
        ("weak/a.ts".into(), import.clone()),
        ("alone/a.ts".into(), String::new()),
        (
            "telescope-rs.toml".into(),
            "layers = [\"Apps\", \"Heart\"]".into(),
        ),
    ];
    files.extend((0..12).map(|index| (format!("near/a{index}.ts"), import.clone())));
    let app = open(&create("ui-strength", &files));
    assert_eq!(focus(&app), "focus");
    let rows = draw(&app);
    let of = |name: &str| {
        rows.iter()
            .find(|row| row.starts_with(name) && row.contains(char::is_numeric))
            .unwrap()
    };
    assert!(of("  near").contains("12 ━"));
    assert!(of("  weak").contains("1 ┄"));
    for text in ["┄ Apps ┄", "┄ Heart ┄", "┄ no link here ┄"] {
        assert_shows(&app, text);
    }
}

#[test]
fn many_modules_open_as_areas() {
    let names: Vec<String> = (0..16)
        .map(|index| {
            let area = ["Shop", "Bank"][index % 2];
            format!("{area}.Part{index:02}")
        })
        .collect();
    let file = |name: &String| (format!("src/{name}/index.ts"), String::new());
    let files: Vec<_> = names.iter().map(file).collect();
    let app = open(&create("ui-areas", &files));
    assert_shows(&app, "Inside of ui-areas (2)");
    assert_shows(&app, "area · 8 files");
    // An area has no history of its own: the question needs something else.
    let asked = press(app.clone(), &[Action::ShowImpact]);
    assert_shows(&asked, "choose a module, a folder or a file first");
    assert_shows(&press(app, &[Action::Enter]), "(8)");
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

#[test]
fn every_level_may_be_a_graph() {
    let (map, effects) = app::update(shop(), Action::ToggleGraph);
    assert_eq!(effects, [Effect::SaveGraph(true)]);
    // The modules of the project are cards too.
    for text in [" Graph ", "╭", "checkout", "catalog", "core"] {
        assert_shows(&map, text);
    }
    // The choice stays when going in.
    let module = press(map, &[Action::Enter]);
    assert_shows(&module, " Graph ");
    assert_eq!(place(&module), ["checkout", "cart/"]);
    for text in ["╭", "cart/", "checkout"] {
        assert_shows(&module, text);
    }
    let rows = press(module.clone(), &[Action::ToggleGraph]);
    assert_shows(&rows, " Map ");
    assert_eq!(rows.screen, module.screen);
    // The arrows walk among the cards, and Enter goes in.
    let folder = press(module, &[Action::Enter]);
    assert_eq!(place(&folder)[0], "cart/");
    let before = focus(&folder);
    let moved = [UP, DOWN, LEFT, RIGHT]
        .into_iter()
        .map(|arrow| press(folder.clone(), &[arrow]))
        .find(|app| focus(app) != before)
        .unwrap();
    assert!(matches!(
        moved.screen,
        Screen::Level {
            at: ColumnFocus::Middle,
            ..
        }
    ));
    // A click on a card puts the focus on it.
    let graph = telescope_rs_tui::graph::graph(&folder).unwrap();
    let card = graph.find(selection::subject(&moved).unwrap()).unwrap();
    let top = graph.extent().top(0);
    let point = Position::new(
        graph.room.x + card.center(),
        graph.room.y + card.area.y + 1 - top,
    );
    let clicked = press(folder, &[Action::Click(point)]);
    assert_eq!(focus(&clicked), focus(&moved));
}
