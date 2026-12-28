//! The screens of a file, the windows and the lists, over real scans of small projects.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Size};
use ratatui::style::Color;
use telescope_rs_core::explorer::Event;
use telescope_rs_core::git::{Patch, PatchKind, PatchLine};
use telescope_rs_core::model::{
    Diff, FileId, Language, Languages, Location, LspStatus, Outline, Project, Pull, Relations,
    Review, Risk, Step, Symbol, SymbolKind, SymbolRef, SymbolTarget,
};
use telescope_rs_core::review::act::{Act, Method, Standing, Verdict};
use telescope_rs_core::{query, scan, source};
use telescope_rs_tui::action::Window;
use telescope_rs_tui::action::{Action, Direction, InReview};
use telescope_rs_tui::app::{self};
use telescope_rs_tui::ask::Request;
use telescope_rs_tui::graph;
use telescope_rs_tui::layout::Zoom;
use telescope_rs_tui::selection;
use telescope_rs_tui::state::{App, ColumnFocus, Effect, Screen};
use telescope_rs_tui::windows;
use telescope_rs_tui::{keymap, reader, scroll, trail, view};

const UP: Action = Action::Move(Direction::Up);
const DOWN: Action = Action::Move(Direction::Down);
const LEFT: Action = Action::Move(Direction::Left);
const RIGHT: Action = Action::Move(Direction::Right);

/// `name` must be unique: the tests run at the same time.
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

/// `hub` is imported by six files and imports two; `cart/deep` is a folder in a folder.
fn shop(name: &str) -> App {
    let hub = "import '../core/hub';\n";
    let root = create(
        name,
        &[
            ("src/cart/a.ts", hub),
            ("src/cart/b.ts", hub),
            ("src/cart/c.ts", hub),
            ("src/cart/deep/d.ts", "import '../a';\n"),
            (
                "src/core/hub.ts",
                "import './x';\nimport './y';\nexport const hub = 1;\n",
            ),
            ("src/core/x.ts", "import '../web/main';\n"),
            ("src/core/y.ts", ""),
            ("src/web/e.ts", hub),
            ("src/web/f.ts", hub),
            ("src/web/main.ts", hub),
        ],
    );
    open(scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap())
}

fn open(project: Project) -> App {
    let app = App {
        size: Size::new(150, 42),
        churn_days: 90,
        ..App::default()
    };
    app::receive(app, Event::ProjectReady(Arc::new(project))).0
}

fn id(app: &App, path: &str) -> FileId {
    query::file_at(app.project.as_ref().unwrap(), Path::new(path)).unwrap()
}

/// Goes to the imports of a file through the search, as the user would.
fn go(app: App, path: &str) -> App {
    let app = press(app, &[Action::StartSearch]);
    let app = path.chars().fold(app, |app, letter| {
        press(app, &[Action::SearchInput(letter)])
    });
    press(app, &[Action::Enter, Action::ShowImports])
}

fn press(app: App, actions: &[Action]) -> App {
    actions
        .iter()
        .fold(app, |app, &action| app::update(app, action).0)
}

fn current(app: &App) -> String {
    let project = app.project.as_ref().unwrap();
    let file = selection::current_file(project, &app.screen).unwrap();
    project.files[file.0 as usize].path.display().to_string()
}

fn render(app: &App) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(app.size.width, app.size.height)).unwrap();
    terminal.draw(|frame| view::draw(frame, app)).unwrap();
    terminal.backend().buffer().clone()
}

fn rows(app: &App) -> Vec<String> {
    let buffer = render(app);
    let row = |y| {
        (0..app.size.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect()
    };
    (0..app.size.height).map(row).collect()
}

fn assert_shows(app: &App, texts: &[&str]) {
    let screen = rows(app).join("\n");
    for text in texts {
        assert!(
            screen.contains(text),
            "“{text}” is not on the screen:\n{screen}"
        );
    }
}

#[test]
fn imports_show_every_neighbor_and_walk_through_them() {
    let app = go(shop("files-imports"), "hub");
    assert_eq!(current(&app), "src/core/hub.ts");
    assert_shows(
        &app,
        &[
            "Import graph",
            "▲ Imported by (6)",
            "▼ Imports (2)",
            "same folder",
        ],
    );
    let board = graph::board_of(app.project.as_ref().unwrap(), &app.screen).unwrap();
    let counts: Vec<_> = board.bands.iter().map(|band| band.items.len()).collect();
    assert_eq!(counts, [6, 1, 2]);

    // A neighbor goes to the center, and `Esc` undoes it.
    let centered = press(app.clone(), &[DOWN, Action::Enter]);
    assert!(matches!(centered.screen, Screen::Imports { .. }));
    assert_ne!(current(&centered), "src/core/hub.ts");
    assert_eq!(
        press(centered, &[Action::Back]).screen,
        press(app, &[DOWN]).screen
    );
}

#[test]
fn the_graph_scrolls_and_zooms_without_moving_the_focus() {
    let app = App {
        size: Size::new(100, 30),
        ..go(shop("files-scroll"), "hub")
    };
    let near = press(app.clone(), &[Action::Zoom(true)]);
    assert_eq!(near.zoom, Zoom::Near);
    assert_shows(&near, &["more", "0 changes"]);
    let wheel = |is_down| Action::Wheel(Position::new(60, 15), is_down);
    let up = press(near.clone(), &[wheel(false)]);
    assert_eq!(up.screen, near.screen);
    assert_ne!(rows(&up), rows(&near));
    assert_eq!(rows(&press(up.clone(), &[wheel(true)])), rows(&near));
    assert_eq!(
        press(near.clone(), &[Action::Scroll(false)]).scroll,
        up.scroll
    );
    // At the end, one step back is seen at once.
    let end = press(near.clone(), &[Action::Edge(true)]);
    assert_eq!(press(end.clone(), &[wheel(true)]).scroll, end.scroll);
    assert_ne!(rows(&press(end.clone(), &[wheel(false)])), rows(&end));
    // Moving the focus brings it back into sight.
    assert_eq!(press(end, &[UP]).scroll, 0);

    let far = press(app.clone(), &[Action::Zoom(false)]);
    let extent = |app: &App| scroll::extent(app).unwrap().height;
    assert!(extent(&far) < extent(&app) && extent(&app) < extent(&near));
    // The direction is not only in the color.
    assert_shows(&far, &["▲ a.ts", "▼ y.ts"]);
    assert_shows(
        &press(far, &[Action::Zoom(false)]),
        &["this is the farthest"],
    );
}

#[test]
fn a_file_opens_among_its_folders() {
    let app = press(shop("files-first"), &[Action::Enter, Action::Enter]);
    assert!(
        matches!(app.screen, Screen::Folders { .. }),
        "{:?}",
        app.screen
    );
    // The columns already have the list of the folder.
    assert_eq!(area(&app, Window::Folder), None);
    let imports = press(app.clone(), &[Action::ShowImports]);
    assert!(area(&imports, Window::Folder).is_some());
    assert_eq!(current(&imports), current(&app));
}

#[test]
fn files_folders_and_modules_can_be_cycled() {
    let app = go(shop("files-cycle"), "cart/a");
    let after = |action| current(&press(app.clone(), &[action]));
    assert_eq!(after(Action::CycleFile(true)), "src/cart/b.ts");
    assert_eq!(after(Action::CycleFile(false)), "src/cart/c.ts");
    assert_eq!(after(Action::CycleFolder(true)), "src/cart/deep/d.ts");
    assert_eq!(after(Action::CycleModule(true)), "src/core/hub.ts");
    assert_eq!(after(Action::CycleModule(false)), "src/web/e.ts");
    // It is the same screen of another file: nothing to undo.
    assert_eq!(
        press(app.clone(), &[Action::CycleFile(true)]).history,
        app.history
    );
}

#[test]
fn a_folder_is_a_graph_of_its_parts() {
    let app = press(go(shop("files-folders"), "cart/a"), &[Action::ShowFolders]);
    assert_shows(
        &app,
        &[
            "Folder: cart",
            "deep/",
            "a.ts",
            "Apart",
            "▲ used 1",
            "▲ 0  ▼ 1",
        ],
    );
    // `deep/` uses `a.ts`, so it is above; above it there is only the folder itself.
    let deep = press(app.clone(), &[UP]);
    assert_eq!(current(&deep), "src/cart/deep/d.ts");
    assert_shows(&deep, &["▼ uses 1"]);
    let inside = press(deep.clone(), &[Action::Enter]);
    assert_shows(&inside, &["Folder: cart/deep", "d.ts"]);
    // From the first box, up to the folder it came from, and then to the module.
    let outside = press(inside, &[UP, Action::Enter]);
    assert_eq!(outside.screen, deep.screen);
    let module = press(outside, &[UP, Action::Enter]);
    assert!(matches!(module.screen, Screen::Module { .. }));

    let contents = press(app, &[Action::Enter]);
    assert!(matches!(contents.screen, Screen::Contents { .. }));
}

/// `hub.ts` with a class of two members and a function.
fn outline(file: FileId) -> Outline {
    let symbol = |name: &str, kind, parent, line| Symbol {
        name: name.into(),
        kind,
        parent,
        location: Location {
            path: "src/core/hub.ts".into(),
            line,
            column: 1,
        },
    };
    Outline {
        file,
        symbols: vec![
            symbol("Hub", SymbolKind::Class, None, 1),
            symbol("items", SymbolKind::Field, Some(0), 2),
            symbol("add", SymbolKind::Method, Some(0), 3),
            symbol("run", SymbolKind::Function, None, 9),
        ],
    }
}

#[test]
fn contents_ask_the_server_and_show_the_symbols() {
    let app = go(shop("files-contents"), "hub");
    let hub = id(&app, "src/core/hub.ts");
    let (app, effects) = app::update(app, Action::ShowContents);
    assert!(effects.contains(&Effect::RequestOutline(hub)));
    assert_shows(&app, &["reading the symbols…"]);

    let failed = Event::LspFailed {
        file: hub,
        message: "typescript-language-server not found".into(),
    };
    let without = app::receive(app.clone(), failed).0;
    assert_shows(
        &without,
        &["typescript-language-server not found · R tries again"],
    );

    let (app, effects) = app::receive(app, Event::OutlineReady(outline(hub)));
    let first = SymbolRef {
        file: hub,
        index: 0,
    };
    assert!(effects.contains(&Effect::RequestRelations(first)));
    assert_shows(
        &app,
        &["class", "Hub", "├─ field items", "└─ method add()", "run()"],
    );

    // Down through the members and on to the next card; sideways between cards.
    let index = |app: &App| match app.screen {
        Screen::Contents { symbol } => symbol.index,
        _ => panic!("still on the contents"),
    };
    assert_eq!(index(&press(app.clone(), &[DOWN, DOWN, DOWN, DOWN])), 3);
    assert_eq!(index(&press(app.clone(), &[RIGHT])), 3);
    assert_eq!(index(&press(app.clone(), &[DOWN, RIGHT, RIGHT])), 0);

    // When the server finishes reading, what it said before may be incomplete.
    let ready = Event::Lsp {
        language: Language::TypeScript,
        status: LspStatus::Ready,
    };
    let effects = app::receive(app, ready).1;
    assert!(effects.contains(&Effect::RequestRelations(first)));
}

#[test]
fn relations_lead_to_the_symbol_in_another_file() {
    let app = go(shop("files-relations"), "main");
    let hub = id(&app, "src/core/hub.ts");
    let main = id(&app, "src/web/main.ts");
    let app = press(app, &[Action::ShowContents]);
    let app = app::receive(
        app,
        Event::OutlineReady(Outline {
            file: main,
            ..outline(main)
        }),
    )
    .0;
    let symbol = SymbolRef {
        file: main,
        index: 0,
    };
    let target = |label: &str, file, line| SymbolTarget {
        label: label.into(),
        file,
        location: Location {
            path: "/lib/std.ts".into(),
            line,
            column: 1,
        },
    };
    let relations = Relations::Calls {
        callers: vec![target("add", Some(hub), 4)],
        callees: vec![target("push", None, 1)],
    };
    let app = app::receive(app, Event::RelationsReady { symbol, relations }).0;
    let app = press(app, &[Action::Enter]);
    assert_shows(
        &app,
        &["▲ Called by (1)", "add() · std.ts", "▼ Calls (1)", "push()"],
    );

    let outside = press(app.clone(), &[RIGHT, Action::Enter]);
    assert_eq!(outside.screen, press(app.clone(), &[RIGHT]).screen);
    assert_shows(&outside, &["outside the project: /lib/std.ts"]);

    // The symbols of the other file arrive later; then the line finds the right one.
    let (app, effects) = app::update(press(app, &[LEFT]), Action::Enter);
    assert!(effects.contains(&Effect::RequestOutline(hub)));
    let app = app::receive(app, Event::OutlineReady(outline(hub))).0;
    let expected = SymbolRef {
        file: hub,
        index: 2,
    };
    assert_eq!(
        app.screen,
        Screen::RelationColumns {
            symbol: expected,
            focus: ColumnFocus::Middle
        }
    );
}

#[test]
fn file_columns_go_from_file_to_file() {
    let app = press(go(shop("files-columns"), "hub"), &[Action::ShowFileColumns]);
    assert_shows(
        &app,
        &["▲ Imported by (6)", "core/ (3)", "▼ Imports (2)", "./y.ts"],
    );
    assert_eq!(current(&press(app.clone(), &[DOWN])), "src/core/x.ts");
    let next = press(app.clone(), &[RIGHT, DOWN, Action::Enter]);
    assert_eq!(current(&next), "src/core/y.ts");
    // It imports nothing: there is no column on the right to go to.
    assert_eq!(press(next.clone(), &[RIGHT]).screen, next.screen);
    assert_eq!(current(&press(next, &[Action::Back])), "src/core/hub.ts");
}

#[test]
fn search_opens_the_chosen_result() {
    let app = press(shop("files-search"), &[Action::StartSearch]);
    assert_shows(&app, &["Search", "SEARCH"]);
    let app = press(app, &[Action::SearchInput('c'), Action::SearchInput('a')]);
    assert_shows(&app, &["module   cart", "found"]);
    let second = press(app.clone(), &[DOWN, Action::Enter]);
    assert!(second.search.is_none());
    assert!(matches!(second.screen, Screen::Folders { .. }));
    let closed = press(app.clone(), &[Action::Back]);
    assert!(closed.search.is_none() && matches!(closed.screen, Screen::Map { .. }));
    let nothing = press(app, &[Action::SearchInput('?'), Action::Enter]);
    assert_shows(&nothing, &["nothing found"]);
}

#[test]
fn a_count_of_links_comes_with_the_links() {
    let app = go(shop("files-links"), "hub");
    let hub = id(&app, "src/core/hub.ts");
    let app = press(app, &[Action::ShowContents]);
    let app = app::receive(app, Event::OutlineReady(outline(hub))).0;
    let symbol = SymbolRef {
        file: hub,
        index: 0,
    };
    let place = SymbolTarget {
        label: "new Hub()".into(),
        file: Some(hub),
        location: Location {
            path: "src/web/main.ts".into(),
            line: 7,
            column: 1,
        },
    };
    let relations = Relations::References(vec![place]);
    let app = app::receive(app, Event::RelationsReady { symbol, relations }).0;
    assert_shows(&app, &["▲ Used at (1)", "main.ts:7 new Hub()"]);
    let indexing = Event::Lsp {
        language: Language::TypeScript,
        status: LspStatus::Indexing,
    };
    let app = app::receive(app, indexing).0;
    assert_shows(&app, &["main.ts:7 new Hub()", "Still reading"]);
}

#[test]
fn the_structure_follows_the_focus() {
    let app = go(shop("files-preview"), "hub");
    let (app, effects) = app::update(app, UP);
    let Some(Effect::ReadSource(path)) = effects.first().cloned() else {
        panic!("{effects:?}");
    };
    // The neighbor, not the file in the center.
    assert!(path.starts_with(&app.project.as_ref().unwrap().root));
    assert!(!path.ends_with("hub.ts"));
    let code = "export class Cart {\n  add() {}\n}\n";
    let text = source::analyze(&Languages::default(), Some(Language::TypeScript), code);
    let app = app::receive_source(app, path.clone(), Ok(text));
    let name = path.file_name().unwrap().to_string_lossy();
    let title = format!("Structure · {name}");
    assert_shows(&app, &[&title, "Types ", "C Cart", "  ƒ add()"]);
    // Already read: nothing to ask for.
    assert!(app::update(app.clone(), Action::ToggleHeat).1.is_empty());

    let failed = app::receive_source(app.clone(), path, Err("permission denied".into()));
    assert_shows(&failed, &["permission denied"]);
    let hidden = press(app.clone(), &[Action::ToggleWindow(Window::Structure)]);
    assert!(!rows(&hidden).join("\n").contains("C Cart"));
    // Nothing is read for a window that is not there.
    assert!(app::update(hidden, DOWN).1.is_empty());
}

#[test]
fn among_the_symbols_the_window_has_their_code() {
    let app = go(shop("files-code"), "hub");
    let hub = id(&app, "src/core/hub.ts");
    let app = press(app, &[Action::ShowContents]);
    let app = app::receive(app, Event::OutlineReady(outline(hub))).0;
    let app = press(app, &[RIGHT]);
    let path = app.project.as_ref().unwrap().root.join("src/core/hub.ts");
    // `run` is on line 9, with a comment above it and 60 lines below.
    let mut code: Vec<String> = (1..8).map(|line| format!("// {line}\n")).collect();
    code[6] = "\n".into();
    code.push("/** Runs. */\nfunction run() {\n  go();\n}\n".into());
    code.extend((0..60).map(|line| format!("const after{line} = 1;\n")));
    let text = source::analyze(
        &Languages::default(),
        Some(Language::TypeScript),
        &code.concat(),
    );
    let app = app::receive_source(app, path, Ok(text));
    assert_shows(
        &app,
        &[
            "Code · hub.ts",
            " 8▎/** Runs. */",
            " 9▎function run() {",
            "11▎}",
            "12 const after0",
        ],
    );
    // The first row is the comment.
    let place = area(&app, Window::Structure).unwrap();
    let click = Action::Click(Position::new(place.x + 5, place.y + 3));
    assert_eq!(press(app, &[click]).reader.unwrap().line, 8);
}

#[test]
fn a_folder_shows_what_is_inside_it() {
    // The module `cart` has no main file.
    let app = go(shop("files-inside"), "cart/a");
    let app = press(app, &[Action::ShowFolders]);
    let folder = press(app.clone(), &[UP]);
    assert_eq!(app::update(app, UP).1, []);
    assert_shows(
        &folder,
        &[
            "Structure · deep/",
            "Files ",
            "d.ts",
            "▲ 0  ▼ 1",
            "click goes there",
        ],
    );
    let title = rows(&folder).remove(0);
    assert!(
        title.contains("cart › deep ") && !title.contains("d.ts"),
        "{title}"
    );
    // No file of it is more the one to read than the others.
    let read = press(folder.clone(), &[Action::OpenReader]);
    assert!(read.reader.is_none());
    assert_shows(&read, &["v reads a file: choose one"]);

    let cart = press(folder, &[UP]);
    assert_shows(
        &cart,
        &[
            "Structure · cart/",
            "Folders ",
            "deep/",
            "1 file",
            "Files ",
            "c.ts",
        ],
    );
    let place = area(&cart, Window::Structure).unwrap();
    // Border, empty row, "Folders", `deep/`, empty row, "Files", `a.ts`.
    let click = |row| Action::Click(Position::new(place.x + 3, place.y + row));
    assert_eq!(current(&press(cart.clone(), &[click(6)])), "src/cart/a.ts");
    let deep = press(cart, &[click(3)]);
    assert!(matches!(deep.screen, Screen::Folders { .. }));
    assert_eq!(current(&deep), "src/cart/deep/d.ts");
}

#[test]
fn the_structure_scrolls_and_leads_to_the_code() {
    let app = go(shop("files-click"), "hub");
    let path = app.project.as_ref().unwrap().root.join("src/core/hub.ts");
    let lines: Vec<String> = (1..=90)
        .map(|line| format!("function f{line}() {{}}"))
        .collect();
    let text = source::analyze(
        &Languages::default(),
        Some(Language::TypeScript),
        &lines.join("\n"),
    );
    let app = app::receive_source(app, path, Ok(text));
    let place = area(&app, Window::Structure).unwrap();
    let pointer = Position::new(place.x + 5, place.y + 2);
    let app = press(app, &[Action::Wheel(pointer, true)]);
    assert_eq!(app.scroll, 0);
    assert_shows(&app, &["ƒ f3()", "v reads the code"]);
    assert!(!rows(&app).join("\n").contains("ƒ f2()"));
    let read = press(app.clone(), &[Action::Click(pointer)]);
    assert_eq!(read.reader.as_ref().unwrap().line, 2);
    assert_shows(&read, &["CODE", "line 3 of 90"]);

    let center = Position::new(100, 20);
    let read = press(read, &[Action::Wheel(center, true)]);
    assert_eq!(read.reader.as_ref().unwrap().line, 5);
    let (_, code) = reader::panes(read.size, false);
    let code = code.unwrap();
    // The wheel took the text along, with three lines above the cursor.
    let click = Action::Click(Position::new(code.x + 9, code.y + 10));
    assert_eq!(press(read.clone(), &[click]).reader.unwrap().line, 12);
    // Out of the dialog, it closes.
    assert!(
        press(read, &[Action::Click(Position::new(0, 41))])
            .reader
            .is_none()
    );

    // Even while a window is chosen.
    let moving = press(app, &[Action::ChooseWindow, Action::OpenReader]);
    assert!(moving.reader.is_some() && moving.windows.chosen.is_none());
}

fn area(app: &App, window: Window) -> Option<ratatui::layout::Rect> {
    let places = windows::places(app);
    let found = places.iter().find(|placed| placed.window == window)?;
    Some(found.area)
}

#[test]
fn a_chosen_window_takes_the_keys() {
    let app = shop("files-windows");
    let home = area(&app, Window::Details).unwrap();
    let chosen = press(app.clone(), &[Action::ChooseWindow]);
    assert_shows(&chosen, &["WINDOW"]);
    let moved = press(chosen, &[Action::PushWindow(Direction::Down), LEFT, DOWN]);
    // The arrows did not reach the map.
    assert_eq!(moved.screen, app.screen);
    assert!(area(&moved, Window::Details).unwrap().y > home.y);

    let back = press(moved, &[Action::Enter, Action::ResetWindows]);
    assert_eq!(area(&back, Window::Details), Some(home));
}

#[test]
fn the_mouse_moves_no_window() {
    let app = shop("files-mouse");
    let home = area(&app, Window::Activity).unwrap();
    let title = Position::new(home.x + 5, home.y);
    let clicked = press(app.clone(), &[Action::Click(title)]);
    assert_eq!(windows::places(&clicked), windows::places(&app));
}

#[test]
fn questions_are_answered_with_lists() {
    let app = shop("files-questions");
    let reading = press(app.clone(), &[Action::ShowReading]);
    assert_shows(
        &reading,
        &[
            "Where to start",
            "Entries",
            "src/web/main.ts",
            "imported by 6",
            "LIST",
        ],
    );
    assert_eq!(
        current(&press(reading, &[Action::Enter])),
        "src/web/main.ts"
    );

    let hub = go(app.clone(), "hub");
    let impact = press(hub.clone(), &[Action::ShowImpact]);
    assert_shows(
        &impact,
        &[
            "Blast radius of src/core/hub.ts",
            "direct 6 · total 8 · 3 modules",
            "2 steps away",
        ],
    );
    // The map keeps the lights until `Esc`.
    let map = press(app.clone(), &[Action::ShowImpact, Action::Back]);
    assert_shows(&map, &["Module map · blast radius of", "◉"]);
    assert!(press(map, &[Action::Back]).lit.is_none());

    // `deep/d.ts` reaches `y.ts`, but not the other way: both orders show the same path.
    for (from, to) in [("deep/d", "core/y"), ("core/y", "deep/d")] {
        let marked = press(go(app.clone(), from), &[Action::MarkPath]);
        let path = press(go(marked, to), &[Action::MarkPath]);
        assert_shows(
            &path,
            &["src/cart/deep/d.ts reaches src/core/y.ts in 3 steps"],
        );
    }

    let cycle = press(app.clone(), &[Action::ShowCycle]);
    assert_shows(
        &cycle,
        &[
            "Why there is a cycle",
            "1 import · the weakest",
            "core → web",
            "▼ main.ts",
        ],
    );
    let loose = press(app.clone(), &[Action::ShowLoose]);
    assert_shows(&loose, &["Loose files", "src/web/e.ts"]);
    assert_shows(
        &press(app, &[Action::ShowLibraries]),
        &["no external library"],
    );
}

#[test]
fn the_branch_lights_what_it_touches() {
    let app = shop("files-diff");
    assert_shows(
        &press(app.clone(), &[Action::ShowDiff]),
        &["nothing changed"],
    );
    let project = Project {
        diff: Some(Diff {
            base: "main".into(),
            files: vec![id(&app, "src/core/y.ts")],
            others: vec!["README.md".into()],
            review: Review::default(),
        }),
        ..Project::clone(app.project.as_ref().unwrap())
    };
    let app = press(open(project), &[Action::ShowDiff]);
    let files = press(app.clone(), &[Action::Review(InReview::Tab(2))]);
    assert_shows(&files, &["2 files changed since main", "README.md"]);
    let map = press(app, &[Action::Back]);
    assert_shows(&map, &["Module map · changed since main", "◉ 1 file"]);
    assert!(press(map, &[Action::ShowDiff]).lit.is_none());
}

#[test]
fn the_trail_is_kept_outside_the_project() {
    let app = go(shop("files-trail"), "hub");
    let root = app.project.as_ref().unwrap().root.clone();
    let (app, effects) = app::update(app, Action::ToggleTrail);
    let marks = vec![PathBuf::from("src/core/hub.ts")];
    let saved = Effect::SaveTrail {
        root: root.clone(),
        marks: marks.clone(),
    };
    assert_eq!(effects.first(), Some(&saved));
    assert_shows(
        &press(app.clone(), &[Action::ShowTrail]),
        &["Trail", "src/core/hub.ts"],
    );
    let effects = app::update(app, Action::ToggleTrail).1;
    assert_eq!(
        effects.first(),
        Some(&Effect::SaveTrail {
            root: root.clone(),
            marks: vec![]
        })
    );

    let file = create("trail-settings", &[]).join("inner/trail.json");
    trail::save(&file, &root, &marks).unwrap();
    trail::save(&file, Path::new("/other"), &marks).unwrap();
    assert_eq!(trail::load(&file).unwrap()[&root], marks);
    trail::save(&file, &root, &[]).unwrap();
    assert_eq!(trail::load(&file).unwrap().len(), 1);
    // What cannot be understood is not overwritten.
    fs::write(&file, "not json").unwrap();
    assert!(trail::save(&file, &root, &marks).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "not json");
}

#[test]
fn every_screen_draws_at_every_size() {
    let app = go(shop("files-sizes"), "hub");
    let hub = id(&app, "src/core/hub.ts");
    let contents = press(app.clone(), &[Action::ShowContents]);
    let contents = app::receive(contents, Event::OutlineReady(outline(hub))).0;
    let screens = [
        press(app.clone(), &[UP]),
        press(app.clone(), &[Action::ShowFolders]),
        press(app.clone(), &[Action::ShowFileColumns]),
        press(
            app.clone(),
            &[Action::StartSearch, Action::SearchInput('c')],
        ),
        press(app.clone(), &[Action::ShowReading]),
        press(app.clone(), &[Action::ToggleHelp]),
        press(app, &[Action::OpenReader]),
        press(contents.clone(), &[Action::Enter]),
        contents,
    ];
    let toggles = [
        Window::Details,
        Window::Activity,
        Window::Folder,
        Window::Structure,
    ]
    .map(Action::ToggleWindow);
    for app in screens {
        for width in [0, 1, 99, 100, 130, 300] {
            for height in [0, 1, 29, 30, 60] {
                for few_colors in [false, true] {
                    if few_colors && (width, height) != (130, 60) {
                        continue;
                    }
                    let app = App {
                        size: Size::new(width, height),
                        few_colors,
                        ..app.clone()
                    };
                    let buffer = render(&app);
                    let is_24_bit = |color| matches!(color, Color::Rgb(..));
                    let found = buffer
                        .content
                        .iter()
                        .any(|cell| is_24_bit(cell.fg) || is_24_bit(cell.bg));
                    assert!(!(few_colors && found));
                    render(&press(app, &toggles));
                }
            }
        }
    }
}

/// A shop under review, with a pull request that changes one file.
fn with_pull_request(name: &str) -> Project {
    let app = shop(name);
    let file = id(&app, "src/core/y.ts");
    Project {
        diff: Some(Diff {
            base: "main".into(),
            files: vec![file],
            others: Vec::new(),
            review: Review {
                steps: vec![Step { file, stamp: 7 }],
                added_imports: vec![(file, id(&app, "src/core/hub.ts"))],
                pull: Some(Pull {
                    number: 3,
                    title: "A change".into(),
                    url: "https://example.com/3".into(),
                    head: "abc".into(),
                    body: "Why it is made".into(),
                    comments: Vec::new(),
                    ..Pull::default()
                }),
                risks: vec![Risk {
                    file,
                    score: 10,
                    reasons: vec!["no test".into()],
                }],
                ..Review::default()
            },
        }),
        ..Project::clone(app.project.as_ref().unwrap())
    }
}

#[test]
fn a_file_of_the_review_is_marked_as_seen() {
    let project = with_pull_request("files-review");
    let root = project.root.clone();
    let app = press(open(project), &[Action::ShowDiff]);
    assert_shows(
        &app,
        &["PR #3: A change", "Read in this order", "0 of 1 files"],
    );

    let (app, effects) = app::update(app, Action::ToggleSeen);
    let seen = [(PathBuf::from("src/core/y.ts"), [7].into())].into();
    assert_eq!(effects, [Effect::SaveReviewed { root, seen }]);
    assert_shows(&app, &["✓      core/y.ts", "1 of 1 files"]);
}

#[test]
fn the_review_has_a_tab_for_each_part() {
    let app = press(open(with_pull_request("files-tabs")), &[Action::ShowDiff]);
    assert_shows(&app, &["1 Summary 0", "2 Files 1", "3 API 0", "5 Talk 0"]);
    let next = Action::Review(InReview::Beside(true));
    assert_shows(&app, &["Only you can answer", "Nothing found"]);
    let files = press(app.clone(), &[next]);
    assert_shows(&files, &["Read by risk"]);
    let structure = press(app.clone(), &[Action::Review(InReview::Tab(4))]);
    assert_shows(&structure, &["New imports"]);
    let talk = press(app.clone(), &[Action::Review(InReview::Beside(false))]);
    assert_shows(&press(talk, &[Action::Enter]), &["Why it is made"]);

    let keys = |letter| keymap::action_for(&app, KeyEvent::from(KeyCode::Char(letter)));
    assert_eq!(keys('4'), Some(Action::Review(InReview::Tab(4))));
    assert_eq!(keys('a'), Some(Action::Review(InReview::Button('a'))));

    // A click on a tab goes there.
    let (line, row) = find(&app, "2 Files");
    let clicked = press(app.clone(), &[Action::Click(Position::new(line, row))]);
    assert_shows(&clicked, &["Read by risk"]);
    let (line, row) = find(&app, "request changes");
    let clicked = press(app, &[Action::Click(Position::new(line, row))]);
    assert_shows(&clicked, &["write the message"]);
}

#[test]
fn the_code_beside_the_review_is_walked_without_leaving_it() {
    let app = press(open(with_pull_request("files-peek")), &[Action::ShowDiff]);
    let line = |kind, text: &str, number| PatchLine {
        kind,
        text: text.into(),
        number,
    };
    let patch = Patch {
        commit: None,
        body: String::new(),
        lines: vec![
            line(PatchKind::File, "src/core/y.ts", None),
            line(PatchKind::Hunk, "@@ -1 +1,3 @@", None),
            line(PatchKind::Added, "const one = 1;", Some(1)),
            line(PatchKind::Context, "const two = 2;", Some(2)),
            line(PatchKind::Added, "const three = 3;", Some(3)),
        ],
        is_cut: false,
    };
    let app = App {
        preview: Some(Arc::new(patch)),
        ..app
    };
    let focus = |app: &App| {
        let frame = app.panel.as_ref().and_then(|panel| panel.review.as_ref());
        frame.and_then(|frame| frame.peek).map(|peek| peek.line)
    };
    let app = press(app, &[Action::Enter]);
    assert!(app.commit.is_none());
    // On the first line that changed, then to the next change and a line up.
    assert_eq!(focus(&app), Some(1));
    let app = press(app, &[Action::NextSymbol(true)]);
    assert_eq!(focus(&app), Some(3));
    let app = press(app, &[UP]);
    assert_eq!(focus(&app), Some(2));
    assert_shows(&app, &["const three = 3;", "back to the list"]);

    let key = |app: &App, letter| keymap::action_for(app, KeyEvent::from(KeyCode::Char(letter)));
    assert_eq!(key(&app, ']'), Some(Action::NextSymbol(true)));
    let (read, effects) = app::update(app.clone(), Action::ToggleSeen);
    assert!(matches!(effects[..], [Effect::SaveReviewed { .. }]));
    assert_shows(&read, &["✓ read"]);

    // The whole file is asked to git.
    let (_, effects) = app::update(app.clone(), Action::Review(InReview::Whole));
    assert!(matches!(&effects[..], [Effect::AskGit(Request::Whole(..))]));

    let back = press(app, &[Action::Back]);
    assert_eq!(focus(&back), None);
    assert!(back.panel.is_some());
}

/// The column and the row of the screen where `text` starts.
fn find(app: &App, text: &str) -> (u16, u16) {
    let rows = rows(app);
    let found = rows.iter().zip(0..).find_map(|(line, row)| {
        let at = line.find(text)?;
        let column = line[..at].chars().count();
        Some((u16::try_from(column).unwrap(), row))
    });
    found.unwrap()
}

#[test]
fn a_narrow_review_has_the_list_alone() {
    let app = press(open(with_pull_request("files-narrow")), &[Action::ShowDiff]);
    assert_shows(&app, &["asking git"]);
    let app = app::resized(app, Size::new(100, 42));
    assert_shows(&app, &["src/core/y.ts"]);
    assert!(!rows(&app).join("\n").contains("asking git"));
}

/// The review of a pull request.
fn acting(name: &str) -> App {
    let app = press(open(with_pull_request(name)), &[Action::ShowDiff]);
    assert_shows(&app, &["NOT APPROVED YET", "approve", "merge"]);
    app
}

/// What the key of a button of the review does.
const fn button(key: char) -> Action {
    Action::Review(InReview::Button(key))
}

fn typed(mut app: App, text: &str) -> App {
    for letter in text.chars() {
        app = press(app, &[Action::SearchInput(letter)]);
    }
    app
}

#[test]
fn a_review_is_sent_only_after_saying_yes() {
    let app = press(acting("files-approve"), &[button('a')]);
    let app = press(typed(app, "fine by me"), &[Action::Enter]);
    assert_shows(&app, &["fine by me", "No, go back", "Yes, approve"]);

    // `No` is in focus: another Enter in a hurry sends nothing.
    let (back, effects) = app::update(app.clone(), Action::Enter);
    assert_eq!(effects, []);
    assert!(!back.is_sending);

    let app = press(app, &[Action::Move(Direction::Down)]);
    let (app, effects) = app::update(app, Action::Enter);
    let act = Act::Review {
        verdict: Verdict::Approve,
        message: "fine by me".into(),
    };
    let sent = Effect::ActOnPull {
        url: "https://example.com/3".into(),
        head: "abc".into(),
        act: act.clone(),
    };
    assert_eq!(effects, [sent]);
    assert_shows(&app, &["sending to the pull request #3"]);
    let app = app::pull::sent(app, &act, Err("gh: not yours".into()));
    assert_shows(&app, &["nothing was done: gh: not yours"]);
}

#[test]
fn asking_for_changes_needs_a_message() {
    let app = press(acting("files-refuse"), &[button('x')]);
    let (app, effects) = app::update(app, Action::Enter);
    assert_eq!(effects, []);
    assert_shows(&app, &["it needs a message"]);
}

#[test]
fn a_merge_needs_the_number_of_the_pull_request() {
    let (app, effects) = app::update(acting("files-merge"), button('m'));
    assert_eq!(
        effects,
        [Effect::PullStanding("https://example.com/3".into())]
    );
    let standing = Standing {
        base: "main".into(),
        is_open: true,
        methods: vec![Method::Squash],
        checks: (2, 1, 0),
        ..Standing::default()
    };
    let app = app::pull::standing(app, Ok(standing));
    assert_shows(&app, &["2 passed · 1 failed", "Squash and merge into main"]);

    // `Go back` is in focus.
    let app = press(app, &[Action::Move(Direction::Up), Action::Enter]);
    assert_shows(&app, &["type 3 and press enter"]);
    let (wrong, effects) = app::update(typed(app.clone(), "4"), Action::Enter);
    assert_eq!(effects, []);
    assert_shows(&wrong, &["not merged"]);

    let (_, effects) = app::update(typed(app, "3"), Action::Enter);
    let merge = Act::Merge(Method::Squash);
    assert!(matches!(&effects[..], [Effect::ActOnPull { act, .. }] if *act == merge));
}

#[test]
fn a_change_opens_its_review_and_the_map_without_one() {
    let receive =
        |app: App, project: Project| app::receive(app, Event::ProjectReady(Arc::new(project))).0;
    let waiting = || App {
        wants_review: true,
        size: Size::new(140, 42),
        ..App::default()
    };
    let changed = with_pull_request("files-start");
    let app = receive(waiting(), changed.clone());
    assert_shows(&app, &["1 Summary"]);
    // The map is behind it.
    let map = press(app, &[Action::Back]);
    assert!(map.panel.is_none() && matches!(map.screen, Screen::Map { .. }));

    let same = Project {
        diff: None,
        ..changed.clone()
    };
    let app = receive(waiting(), same);
    assert!(app.panel.is_none());
    assert_shows(&app, &["nothing changed, so there is no review"]);
    // What changes later does not open over what is being read.
    assert!(receive(app, changed).panel.is_none());
}
