//! The code dialog.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Size;
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::{
    FileId, Languages, Location, Outline, Relations, Symbol, SymbolKind, SymbolRef, SymbolTarget,
};
use telescope_rs_core::{query, scan, source};
use telescope_rs_tui::app::{self};
use telescope_rs_tui::state::{App, ColumnFocus, Effect, Screen};
use telescope_rs_tui::{keymap, reader, view};

#[path = "../../core/tests/common/shop.rs"]
mod shop;

/// 60 lines: `Hub` on line 5, with `add` on line 10, and `run` on line 40. Line 50 is long.
fn code() -> String {
    (1..=60)
        .map(|line| match line {
            5 => "export class Hub {\n".to_owned(),
            10 => "  add(quantity: number) {}\n".to_owned(),
            11 => "}\n".to_owned(),
            40 => "export function run() { /* Queue quantity */ }\n".to_owned(),
            50 => format!("// {}far away\n", " ".repeat(200)),
            _ => format!("// line {line}\n"),
        })
        .collect()
}

/// Opens a project of two files, on the symbols of `src/a/hub.ts`. `name` must be unique:
/// the tests run at the same time.
fn open(name: &str) -> App {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    for (path, content) in [("src/a/hub.ts", code()), ("src/b/empty.ts", String::new())] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let app = App {
        size: Size::new(150, 42),
        churn_days: 90,
        ..App::default()
    };
    let app = app::receive(app, Event::ProjectReady(Arc::new(project))).0;
    let hub = id(&app, "src/a/hub.ts");
    App {
        screen: Screen::Contents {
            symbol: SymbolRef {
                file: hub,
                index: 0,
            },
        },
        ..app
    }
}

fn id(app: &App, path: &str) -> FileId {
    query::file_at(app.project.as_ref().unwrap(), Path::new(path)).unwrap()
}

fn outline(app: &App) -> Outline {
    let symbol = |name: &str, kind, parent, line| Symbol {
        name: name.into(),
        kind,
        parent,
        location: Location {
            path: "src/a/hub.ts".into(),
            line,
            column: 1,
        },
    };
    Outline {
        file: id(app, "src/a/hub.ts"),
        symbols: vec![
            symbol("Hub", SymbolKind::Class, None, 5),
            symbol("add", SymbolKind::Method, Some(0), 10),
            symbol("run", SymbolKind::Function, None, 40),
        ],
    }
}

fn with_outline(app: App) -> App {
    let outline = outline(&app);
    app::receive(app, Event::OutlineReady(outline)).0
}

/// Presses keys as the terminal sends them, running the reads they ask for.
fn press(app: App, keys: &[KeyCode]) -> App {
    keys.iter().fold(app, |app, &key| {
        let Some(action) = keymap::action_for(&app, key.into()) else {
            return app;
        };
        let (app, effects) = app::update(app, action);
        run(app, effects)
    })
}

fn run(app: App, effects: Vec<Effect>) -> App {
    effects.into_iter().fold(app, |app, effect| match effect {
        Effect::ReadSource(path) => {
            let text =
                source::read(&Languages::default(), &path).map_err(|error| error.to_string());
            app::receive_source(app, path, text)
        }
        Effect::FindDeclaration { name, paths } => {
            let found = source::declarations(&Languages::default(), &paths, &name);
            let (app, effects) = app::receive_declarations(app, &name, &found);
            run(app, effects)
        }
        _ => app,
    })
}

fn type_text(app: App, text: &str) -> App {
    let keys: Vec<_> = text.chars().map(KeyCode::Char).collect();
    press(app, &keys)
}

/// Line in focus, from 1.
fn line(app: &App) -> usize {
    app.reader.as_ref().unwrap().line + 1
}

fn screen(app: &App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(app.size.width, app.size.height)).unwrap();
    terminal.draw(|frame| view::draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let row = |y| (0..app.size.width).map(move |x| buffer[(x, y)].symbol());
    (0..app.size.height)
        .map(|y| row(y).collect::<String>() + "\n")
        .collect()
}

fn assert_shows(app: &App, texts: &[&str]) {
    let screen = screen(app);
    for text in texts {
        assert!(screen.contains(text), "“{text}” is not here:\n{screen}");
    }
}

const V: KeyCode = KeyCode::Char('v');

#[test]
fn opens_on_the_symbol_in_focus() {
    let app = with_outline(open("reader-open"));
    let app = press(app, &[KeyCode::Down, V]);
    assert_eq!(line(&app), 10);
    assert_shows(
        &app,
        &[
            "CODE",
            "src/a/hub.ts",
            "a · imported by 0 · imports 0",
            "line 10 of 60",
            "class Hub",
            "  method add()",
            "10    add(quantity: number) {}",
        ],
    );
    assert!(press(app.clone(), &[V]).reader.is_none());
    assert!(press(app, &[KeyCode::Esc]).reader.is_none());
}

#[test]
fn asks_for_what_is_missing() {
    let app = open("reader-effects");
    let hub = id(&app, "src/a/hub.ts");
    let root = app.project.as_ref().unwrap().root.clone();
    // The preview already read it; the dialog cannot count on that.
    let app = App {
        source: None,
        ..app
    };
    let action = keymap::action_for(&app, KeyEvent::from(V)).unwrap();
    let (app, effects) = app::update(app, action);
    assert!(effects.contains(&Effect::RequestOutline(hub)));
    assert!(effects.contains(&Effect::ReadSource(root.join("src/a/hub.ts"))));
    assert_shows(&app, &["reading…", "reading the symbols…"]);
    // The answer about another file came too late to matter.
    let late = app::receive_source(app.clone(), root.join("src/b/empty.ts"), Ok(<_>::default()));
    assert_eq!(late.source, app.source);
    assert_shows(&run(app, effects), &["line 1 of 60", "// line 1"]);
}

/// Presses keys that are letters, in the notation of Neovim: `gg`, `12G`, `<C-d>`.
fn keys(mut app: App, text: &str) -> App {
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let control = rest
            .strip_prefix("<C-")
            .and_then(|rest| rest.chars().next());
        let key = match control {
            Some(letter) => {
                rest = &rest["<C-x>".len()..];
                KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)
            }
            None => {
                rest = &rest[letter.len_utf8()..];
                match letter {
                    '\r' => KeyCode::Enter.into(),
                    '\t' => KeyCode::Tab.into(),
                    _ => KeyCode::Char(letter).into(),
                }
            }
        };
        if let Some(action) = keymap::action_for(&app, key) {
            let (next, effects) = app::update(app, action);
            app = run(next, effects);
        }
    }
    app
}

/// Line and column of the cursor, from 1.
fn cursor(app: &App) -> (usize, usize) {
    let reader = app.reader.as_ref().unwrap();
    (reader.line + 1, reader.column + 1)
}

/// First line of the code on the screen, from 1.
fn top(app: &App) -> usize {
    let reader = app.reader.as_ref().unwrap();
    let area = reader::code_area(app.size);
    reader::corner(app, reader, area).0 + 1
}

#[test]
fn walks_through_the_lines_and_stops_at_the_ends() {
    let app = press(open("reader-lines"), &[V]);
    let after = |text: &str| line(&keys(app.clone(), text));
    assert_eq!(line(&press(app.clone(), &[KeyCode::Up])), 1);
    assert_eq!(after("jjk"), 2);
    assert_eq!(after("Gj"), 60);
    assert_eq!(after("Ggg"), 1);
    for (text, expected) in [
        ("5j", 6),
        ("12G", 12),
        ("12gg", 12),
        ("999G", 60),
        ("G9k", 51),
    ] {
        assert_eq!(after(text), expected, "{text}");
    }
    let page = line(&press(app.clone(), &[KeyCode::PageDown]));
    assert!((10..60).contains(&page));
    assert_eq!(after("<C-f>"), page);
    assert_eq!(after(" <C-b>"), 1);
    assert_eq!(line(&press(app.clone(), &[KeyCode::PageDown; 9])), 60);
    let half = after("<C-d>");
    assert!((5..page).contains(&half));
    assert_eq!(after("<C-d><C-u>"), 1);
    assert_eq!(after("7<C-d>"), 8);
    assert_shows(&keys(app, "G"), &["60  // line 60"]);
}

#[test]
fn the_cursor_walks_inside_the_line() {
    let app = keys(press(open("reader-column"), &[V]), "10G");
    // `  add(quantity: number) {}`
    for (text, expected) in [
        ("^", (10, 3)),
        ("w", (10, 3)),
        ("wfn", (10, 10)),
        ("wfn;", (10, 17)),
        ("wfn;,", (10, 10)),
        ("wt)", (10, 22)),
        ("$F(", (10, 6)),
        ("$%", (10, 25)),
        ("2W", (10, 17)),
        ("e", (10, 5)),
        ("$b", (10, 25)),
        ("$ge", (10, 23)),
        ("7|", (10, 7)),
        ("$0", (10, 1)),
        // The column comes back after a shorter line.
        ("$k", (9, 9)),
        ("20|kj", (10, 20)),
        // A letter that is not there, and two keys that mean nothing.
        ("fz", (10, 1)),
        ("gxl", (10, 2)),
    ] {
        assert_eq!(cursor(&keys(app.clone(), text)), expected, "{text}");
    }
    assert_shows(&keys(app.clone(), "^"), &["line 10 of 60 · column 3"]);
    // What was typed so far is on the screen, and `Esc` only forgets it.
    let waiting = keys(app, "12g");
    assert_shows(&waiting, &["12g"]);
    let forgotten = press(waiting, &[KeyCode::Esc]);
    assert_eq!(cursor(&keys(forgotten, "j")), (11, 1));
}

#[test]
fn the_screen_follows_the_cursor() {
    let app = keys(press(open("reader-screen"), &[V]), "30G");
    let rows = usize::from(reader::rows(app.size));
    let after = |text: &str| keys(app.clone(), text);
    // Three lines are always in sight around the cursor.
    assert_eq!(top(&after("zt")), 27);
    assert_eq!(top(&after("zb")), 34 - rows);
    assert_eq!(top(&after("zz")), 30 - rows / 2);
    let middle = after("zz");
    let first = top(&middle);
    for text in ["H", "M", "L", "jjk"] {
        assert_eq!(top(&keys(middle.clone(), text)), first, "{text}");
    }
    assert_eq!(line(&keys(middle.clone(), "H")), first + 3);
    assert_eq!(line(&keys(middle.clone(), "L")), first + rows - 4);
    assert_eq!(line(&keys(app.clone(), "ggH")), 1);
    let down = keys(middle.clone(), "<C-e>");
    assert_eq!((top(&down), line(&down)), (first + 1, 30));
    let far = keys(middle, "20<C-e>");
    assert!(line(&far) >= top(&far) + 3 || top(&far) + rows > 60);
}

#[test]
fn long_lines_scroll_sideways() {
    let app = keys(press(open("reader-side"), &[V]), "50G");
    assert!(!screen(&app).contains("far away"));
    let moved = keys(app.clone(), "$");
    assert_shows(&moved, &["far away", "column 211"]);
    // Down and up, at the end of each line.
    assert_eq!(cursor(&keys(moved.clone(), "jk")), (50, 211));
    let back = keys(moved, "0");
    assert_eq!(screen(&back), screen(&app));
}

#[test]
fn jumps_can_be_undone() {
    let app = keys(press(open("reader-jumps"), &[V]), "10G40G/quantity\r");
    assert_eq!(cursor(&app), (40, 34));
    let back = keys(app.clone(), "<C-o>");
    assert_eq!(line(&back), 40);
    let first = keys(app.clone(), "3<C-o>");
    assert_eq!(line(&first), 1);
    assert_eq!(line(&keys(first.clone(), "\t")), 10);
    assert_eq!(line(&keys(first.clone(), "2<C-i>")), 40);
    assert_shows(&keys(first, "<C-o>"), &["no jump to go back from"]);
    // A new jump forgets what was ahead.
    let other = keys(back, "gg\t");
    assert_shows(&other, &["no jump to go forward to"]);
    // With symbols, `Tab` goes to them, and back.
    let list = keys(with_outline(app), "gg\t");
    assert!(list.reader.as_ref().unwrap().in_symbols);
    let down = keys(list, "j");
    assert_eq!(line(&down), 5);
    assert!(!keys(down, "\t").reader.unwrap().in_symbols);
}

#[test]
fn a_word_leads_to_the_others_and_to_its_declaration() {
    let app = keys(press(open("reader-word"), &[V]), "10Gfq");
    assert_eq!(cursor(&app), (10, 7));
    let next = keys(app.clone(), "*");
    assert_eq!(cursor(&next), (40, 34));
    assert_eq!(cursor(&keys(next.clone(), "#")), (10, 7));
    // Whole words: `line` is not in `outline`, nor is it `Line`.
    assert_eq!(cursor(&keys(app.clone(), "/ub\r")), (5, 15));
    assert_shows(
        &keys(app.clone(), "gd"),
        &["quantity is declared neither here nor"],
    );
    let run = keys(app, "40G0wwgd");
    assert_eq!(cursor(&run), (40, 17));
    assert_eq!(run.notice.as_deref(), Some("run is declared here"));
}

#[test]
fn a_declaration_may_be_in_a_file_that_is_imported() {
    let root = shop::create();
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let app = App {
        size: Size::new(150, 42),
        ..App::default()
    };
    let app = app::receive(app, Event::ProjectReady(Arc::new(project))).0;
    let app = on_file(app.clone(), id(&app, "src/checkout/cart/CartPage.tsx"));
    let start = keys(app, "v/CartStore\r");
    let there = keys(start.clone(), "gd");
    let reader = there.reader.as_ref().unwrap();
    assert!(reader.path.ends_with("src/checkout/cart/cartStore.ts"));
    let (_, source) = there.source.as_ref().unwrap();
    let line = &source.as_ref().unwrap().lines[reader.line];
    assert!(line[reader.column..].starts_with("CartStore"), "{line}");
    let back = keys(there, "<C-o>").reader.unwrap();
    let start = start.reader.unwrap();
    assert_eq!((back.path, back.line), (start.path, start.line));
}

fn on_file(app: App, file: FileId) -> App {
    App {
        screen: Screen::FileColumns {
            file,
            focus: ColumnFocus::Middle,
        },
        ..app
    }
}

#[test]
fn a_late_declaration_does_no_harm() {
    let mut app = press(open("reader-late"), &[V]);
    app.reader.as_mut().unwrap().asked = Some("add".into());
    let place = Location {
        path: app.reader.as_ref().unwrap().path.clone(),
        line: 10,
        column: 3,
    };
    let answer = |app: App| app::receive_declarations(app, "add", std::slice::from_ref(&place)).0;
    assert_eq!(cursor(&answer(app.clone())), (10, 3));
    // The user went on.
    assert_eq!(cursor(&answer(keys(app, "j"))), (2, 1));
}

#[test]
fn commands_go_somewhere() {
    let app = press(open("reader-commands"), &[V]);
    let after = |text: &str| keys(app.clone(), text);
    assert_shows(&after(":4"), &[":4█"]);
    for (text, expected) in [
        (":42\r", (42, 1)),
        (":10\r", (10, 3)),
        (":$\r", (60, 1)),
        (":$-3\r", (57, 1)),
        ("5G:+2\r", (7, 1)),
        ("5G:-\r", (4, 1)),
        (":0\r", (1, 1)),
        ("5G3:\r", (7, 1)),
        (":/quantity\r", (10, 7)),
        (":?quantity\r", (40, 34)),
    ] {
        assert_eq!(cursor(&after(text)), expected, "{text}");
    }
    assert!(after(":q\r").reader.is_none());
    let unknown = after("5G:w\r");
    assert_eq!(line(&unknown), 5);
    assert_shows(&unknown, &["“:w” is not a command to go somewhere"]);
    let clean = after("/quantity\r:noh\r");
    assert!(clean.reader.unwrap().find.is_empty());
    // Esc, and erasing past the beginning, only leave the command.
    let left = press(after(":4"), &[KeyCode::Esc]);
    assert_eq!(line(&left), 1);
    let erased = press(after(":4"), &[KeyCode::Backspace; 2]);
    assert!(erased.reader.unwrap().typing.is_none());

    let other = after("5G:e empty.ts\r");
    assert!(
        other
            .reader
            .as_ref()
            .unwrap()
            .path
            .ends_with("src/b/empty.ts")
    );
    assert_shows(&other, &["src/b/empty.ts", "empty file"]);
    assert_eq!(line(&keys(other, "<C-o>")), 5);
    assert_shows(&after(":e nothing.ts\r"), &["no file is “nothing.ts”"]);
}

#[test]
fn symbols_lead_through_the_code() {
    let app = press(
        with_outline(open("reader-symbols")),
        &[V, KeyCode::Char('g'), KeyCode::Char('g')],
    );
    let after = |text: &str| line(&keys(app.clone(), text));
    assert_eq!(after("]]"), 5);
    assert_eq!(after("4]]"), 40);
    assert_eq!(after("G[[[["), 10);
    assert_eq!(after("[["), 1);
    // In the list, the arrows do the same, until `Enter` goes back to the code.
    let list = [KeyCode::BackTab, KeyCode::Down, KeyCode::Down];
    assert_eq!(after("gOjj"), 10);
    let code = press(
        app.clone(),
        &[&list[..], &[KeyCode::Enter, KeyCode::Down]].concat(),
    );
    assert_eq!(line(&code), 11);

    // Without room for both, the list takes the place of the code.
    let small = App {
        size: Size::new(100, 30),
        ..app
    };
    assert!(!screen(&small).contains("method add()"));
    assert_shows(&press(small, &[KeyCode::BackTab]), &["method add()"]);
}

#[test]
fn finds_text() {
    let app = press(
        open("reader-find"),
        &[
            V,
            KeyCode::Char('g'),
            KeyCode::Char('g'),
            KeyCode::Char('/'),
        ],
    );
    // Letters that are commands elsewhere are text here.
    let typing = type_text(app.clone(), "qnvg");
    assert_shows(&typing, &["/qnvg█"]);
    assert!(
        press(typing, &[KeyCode::Esc])
            .reader
            .unwrap()
            .find
            .is_empty()
    );

    let app = type_text(app, "quantityx");
    let app = press(app, &[KeyCode::Backspace, KeyCode::Enter]);
    assert_eq!(line(&app), 10);
    assert_shows(&app, &["line 10 of 60 · column 7 · “quantity”"]);
    let (next, previous) = (KeyCode::Char('n'), KeyCode::Char('N'));
    let after = |keys: &[KeyCode]| line(&press(app.clone(), keys));
    assert_eq!(after(&[next]), 40);
    assert_eq!(after(&[next, next]), 10);
    assert_eq!(after(&[previous]), 40);

    let missing = type_text(press(app, &[KeyCode::Char('/')]), "nowhere");
    let missing = press(missing, &[KeyCode::Enter]);
    assert_eq!(line(&missing), 10);
    assert_shows(&missing, &["“nowhere” is not in this file"]);
}

#[test]
fn enter_goes_to_the_links_and_back() {
    let app = with_outline(open("reader-links"));
    let before = app.screen.clone();
    let app = keys(app, "vG");
    let links = press(app.clone(), &[KeyCode::Enter]);
    let Screen::RelationColumns { symbol, .. } = links.screen else {
        panic!("not on the links");
    };
    assert_eq!(symbol.index, 2);
    assert!(links.reader.is_none());
    assert_eq!(press(links, &[KeyCode::Esc]).screen, before);
    let early = keys(app, "gg\r");
    assert_shows(&early, &["this line comes before every symbol"]);
}

#[test]
fn shows_a_file_from_outside_the_project() {
    let app = with_outline(open("reader-outside"));
    let outside = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs");
    let symbol = SymbolRef {
        file: id(&app, "src/a/hub.ts"),
        index: 0,
    };
    let relations = Relations::References(vec![SymbolTarget {
        label: "main".into(),
        file: None,
        location: Location {
            path: outside,
            line: 3,
            column: 1,
        },
    }]);
    let app = app::receive(app, Event::RelationsReady { symbol, relations }).0;
    let app = App {
        screen: Screen::RelationColumns {
            symbol,
            focus: ColumnFocus::Left(0),
        },
        ..app
    };
    let app = press(app, &[V]);
    assert_eq!(line(&app), 3);
    assert_shows(
        &app,
        &[
            "outside the project",
            "no symbols",
            "use std::process::ExitCode;",
        ],
    );
}

#[test]
fn files_without_code_say_why() {
    let app = open("reader-empty");
    let file = id(&app, "src/b/empty.ts");
    let on = |app: App| App {
        screen: Screen::FileColumns {
            file,
            focus: ColumnFocus::Middle,
        },
        ..app
    };
    let keys = [
        V,
        KeyCode::Down,
        KeyCode::End,
        KeyCode::PageUp,
        KeyCode::Right,
    ];
    let shown = press(on(app.clone()), &keys);
    assert_shows(&shown, &["empty file"]);
    let find = type_text(press(shown, &[KeyCode::Char('/')]), "x");
    assert_shows(&press(find, &[KeyCode::Enter]), &["is not in this file"]);

    let path: PathBuf = app.project.as_ref().unwrap().root.join("src/b/empty.ts");
    fs::remove_file(path).unwrap();
    let gone = press(on(app), &[V, KeyCode::Down]);
    // The words are of the system; the number is the same on all of them.
    assert_shows(&gone, &["(os error 2)"]);
}

#[test]
fn draws_at_every_size() {
    let app = press(with_outline(open("reader-sizes")), &[V]);
    let screens = [
        app.clone(),
        press(app.clone(), &[KeyCode::BackTab, KeyCode::Right]),
        type_text(press(app, &[KeyCode::Char('/')]), "line"),
    ];
    for app in screens {
        for width in [0, 40, 100, 109, 110, 200] {
            for height in [0, 5, 30, 60] {
                for few_colors in [false, true] {
                    let app = App {
                        size: Size::new(width, height),
                        few_colors,
                        ..app.clone()
                    };
                    screen(&app);
                    press(app, &[KeyCode::PageDown, KeyCode::Down, KeyCode::Enter]);
                }
            }
        }
    }
}
