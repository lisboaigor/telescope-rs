//! The mouse, on everything that can be clicked. Each click is where the text is on the screen.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Size};
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::Languages;
use telescope_rs_core::{query, scan};
use telescope_rs_tui::action::{Action, Direction, Window};
use telescope_rs_tui::keymap;
use telescope_rs_tui::keys;
use telescope_rs_tui::layout::MIN_SIZE;
use telescope_rs_tui::state::dialogs::Page;
use telescope_rs_tui::state::{App, ColumnFocus, Effect, Screen};
use telescope_rs_tui::{app, scroll, selection, view, windows};

/// `hub` is imported from three modules, and imports `x`.
fn shop(name: &str) -> App {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    let hub = "import '../core/hub';\n";
    for (path, text) in [
        ("src/cart/a.ts", hub),
        ("src/cart/b.ts", hub),
        ("src/cart/deep/d.ts", "import '../a';\n"),
        ("src/core/hub.ts", "import './x';\nexport const hub = 1;\n"),
        ("src/core/x.ts", "export const x = 1;\n"),
        ("src/web/main.ts", hub),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let app = App {
        size: Size::new(150, 42),
        churn_days: 90,
        ..App::default()
    };
    app::receive(app, Event::ProjectReady(Arc::new(project))).0
}

fn press(app: App, actions: &[Action]) -> App {
    let actions = actions.iter();
    actions.fold(app, |app, &action| app::update(app, action).0)
}

fn rows(app: &App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(app.size.width, app.size.height)).unwrap();
    terminal.draw(|frame| view::draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let row = |y| (0..app.size.width).map(move |x| buffer[(x, y)].symbol());
    (0..app.size.height).map(|y| row(y).collect()).collect()
}

/// Where a text is, the first time it is on the screen.
fn find(app: &App, text: &str) -> Position {
    let rows = rows(app);
    let found = rows
        .iter()
        .zip(0..)
        .find_map(|(row, y)| Some((row.find(text)?, row, y)));
    let Some((start, row, y)) = found else {
        panic!("“{text}” is not on the screen:\n{}", rows.join("\n"));
    };
    Position::new(row[..start].chars().count() as u16, y)
}

fn at(position: Position, right: u16) -> Action {
    Action::Click(Position::new(position.x + right, position.y))
}

/// A click `right` cells after the beginning of a text.
fn click(app: App, text: &str, right: u16) -> App {
    let action = at(find(&app, text), right);
    press(app, &[action])
}

/// What is in focus, by its path.
fn focus(app: &App) -> String {
    let project = app.project.as_ref().unwrap();
    match selection::focused(app, project).unwrap() {
        query::Hit::Module(id) => project.modules[id.0 as usize].name.clone(),
        query::Hit::Folder(id) => format!("{}/", project.folders[id.0 as usize].path.display()),
        query::Hit::File(id) => project.files[id.0 as usize].path.display().to_string(),
    }
}

/// The folder of `hub`, with the focus on it.
fn open_hub(app: App) -> App {
    let mut app = press(app, &[Action::StartSearch]);
    for letter in "hub".chars() {
        app = press(app, &[Action::SearchInput(letter)]);
    }
    press(app, &[Action::Enter])
}

#[test]
fn a_click_chooses_and_another_one_opens() {
    let app = shop("mouse-graph");
    let web = find(&app, "▲ web ");
    let chosen = press(app.clone(), &[at(web, 3)]);
    assert!(matches!(chosen.screen, Screen::Level { .. }));
    assert_eq!(focus(&chosen), "web");
    let opened = press(chosen.clone(), &[at(web, 3)]);
    assert_eq!(focus(&opened), "src/web/main.ts");
    // Below the lists there is nothing.
    let nothing = press(chosen.clone(), &[Action::Click(Position::new(web.x, 34))]);
    assert_eq!(nothing.screen, chosen.screen);

    let right = keymap::action_for_mouse(ratatui::crossterm::event::MouseEvent {
        kind: ratatui::crossterm::event::MouseEventKind::Down(
            ratatui::crossterm::event::MouseButton::Right,
        ),
        column: 0,
        row: 0,
        modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
    });
    assert_eq!(press(opened, &[right.unwrap()]).screen, chosen.screen);
}

#[test]
fn choosing_with_a_click_moves_nothing() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mouse-still");
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(root.join("src/many")).unwrap();
    for index in 0..60 {
        let path = root.join(format!("src/many/f{index:02}.ts"));
        fs::write(path, "import './z';\n").unwrap();
    }
    fs::write(root.join("src/many/z.ts"), "").unwrap();
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let app = App {
        size: MIN_SIZE,
        ..App::default()
    };
    let app = app::receive(app, Event::ProjectReady(Arc::new(project))).0;
    let app = press(app, &[Action::Enter, Action::Edge(false)]);
    let extent = scroll::extent(&app).unwrap();
    assert!(extent.height > extent.visible, "it has to scroll");
    let place = find(&app, "▲ f07.ts");
    let chosen = press(app, &[at(place, 4)]);
    assert_eq!(focus(&chosen), "src/many/f07.ts");
    assert_eq!(find(&chosen, "▶ f07.ts"), place);
    // So that a second click is on the same row.
    let opened = press(chosen, &[at(place, 4)]);
    assert!(matches!(opened.screen, Screen::Contents { .. }));
}

#[test]
fn tabs_path_and_links_lead_to_their_places() {
    let mut app = press(shop("mouse-links"), &[Action::StartSearch]);
    for letter in "hub".chars() {
        app = press(app, &[Action::SearchInput(letter)]);
    }
    // A result of the search.
    let app = click(app, "src/core/hub.ts", 2);
    assert_eq!(focus(&app), "src/core/hub.ts");
    assert!(app.search.is_none());

    let imports = press(app.clone(), &[Action::ShowImports]);
    assert!(matches!(imports.screen, Screen::FileColumns { .. }));
    let contents = click(imports.clone(), " s contents ", 4);
    assert!(matches!(contents.screen, Screen::Contents { .. }));

    // The windows: a link in the details, and a file of the folder.
    let main = click(imports.clone(), "src/web/main.ts", 3);
    assert_eq!(focus(&main), "src/web/main.ts");
    let other = click(imports.clone(), "x.ts ", 1);
    assert_eq!(focus(&other), "src/core/x.ts");
    assert!(matches!(other.screen, Screen::FileColumns { .. }));

    // The path of the level, and the one on the first row.
    let whole = click(app.clone(), "mouse-links ›", 3);
    assert_eq!(focus(&whole), "core");
    assert_eq!(press(whole, &[Action::Undo]).screen, app.screen);
    let module = click(imports, "› core ›", 3);
    assert_eq!(module.screen, app.screen);

    // A link of one side: chosen, followed, and the pin dropped.
    let user = click(app, "  web ", 3);
    assert_eq!(focus(&user), "web");
    let followed = click(user, "  web ", 3);
    let dropped = click(followed.clone(), "who uses hub.ts", 2);
    assert_ne!(dropped.screen, followed.screen);
    assert_eq!(focus(&dropped), "web");
}

#[test]
fn lists_and_columns_open_with_one_click() {
    let app = press(shop("mouse-lists"), &[Action::ShowReading]);
    let read = click(app.clone(), "src/core/hub.ts", 4);
    assert!(read.panel.is_none());
    assert_eq!(focus(&read), "src/core/hub.ts");
    // A heading leads nowhere, and out of the list closes it.
    assert!(click(app.clone(), "Heart: the most", 1).panel.is_some());
    let outside = press(app, &[Action::Click(Position::new(1, 3))]);
    assert!(outside.panel.is_none());

    let columns = press(read, &[Action::ShowImports]);
    let chosen = click(columns.clone(), "x.ts  ", 1);
    assert_eq!(focus(&chosen), "src/core/x.ts");
    let user = click(columns.clone(), "web/main.ts", 1);
    assert_eq!(focus(&user), "src/web/main.ts");
    let wheel = Action::Wheel(find(&columns, "web/main.ts"), true);
    let Screen::FileColumns { focus, .. } = press(columns, &[wheel]).screen else {
        panic!("other screen");
    };
    assert_eq!(focus, ColumnFocus::Left(0));
}

#[test]
fn the_keys_on_the_screen_are_buttons() {
    let app = app::resized(shop("mouse-keys"), Size::new(200, 42));
    let search = click(app.clone(), "/  search", 0);
    assert!(search.search.is_some());
    let cancelled = click(search, "esc  cancel", 6);
    assert!(cancelled.search.is_none());

    let help = click(app.clone(), "all keys", 2);
    assert_eq!(help.help, Some(Page::Explore));
    let windows_page = click(help.clone(), " Windows ", 2);
    assert_eq!(windows_page.help, Some(Page::Windows));
    let hidden = click(windows_page, "activity ", 1);
    assert_eq!(hidden.help, None);
    assert!(!windows::is_shown(&hidden, Window::Activity));
    // A key of the code dialog, without the dialog.
    let code = click(help.clone(), " Code ", 2);
    let code = click(code, "its declaration", 1);
    assert_eq!(code.help, Some(Page::Code));
    assert_eq!(code.notice.as_deref(), Some("this key does nothing here"));
    assert_eq!(
        press(help, &[Action::Click(Position::new(0, 2))]).help,
        None
    );

    // Each one of a pair.
    let git = press(app, &[Action::OpenGit]);
    let next = click(git.clone(), "← →  views", 2);
    assert_ne!(next.tab, git.tab);
    let tags = click(git, " Tags ", 2);
    assert_eq!(tags.tab.name(), "Tags");
}

#[test]
fn every_key_on_the_last_row_is_one() {
    let app = shop("mouse-bar");
    let states = [
        vec![],
        vec![Action::Enter],
        vec![Action::ShowReading],
        vec![Action::OpenGit],
        vec![Action::ToggleHelp],
        vec![Action::StartSearch],
        vec![Action::OpenReader],
        vec![Action::ChooseWindow],
    ];
    for actions in states {
        let app = press(app.clone(), &actions);
        for (names, text) in keys::bar(&app) {
            for name in *names {
                let is_several = name.contains("arrows");
                let keys = keymap::keys_of(name);
                assert_eq!(keys.is_none(), is_several, "{name}: {text}");
                let mut app = app.clone();
                for key in keys.unwrap_or_default() {
                    let action = keymap::action_for(&app, key);
                    let action = action.unwrap_or_else(|| panic!("{name} does nothing"));
                    app = press(app, &[action]);
                }
            }
        }
    }
}

#[test]
fn windows_hide_answer_and_resize() {
    let app = shop("mouse-windows");
    let app = press(open_hub(app), &[Action::ShowContents]);
    let places = windows::places(&app);
    let mut places = places.iter();
    let activity = places.find(|placed| placed.window == Window::Activity);
    let number = activity.unwrap().number().as_position();
    let hidden = press(app.clone(), &[at(number, 1)]);
    assert!(!windows::is_shown(&hidden, Window::Activity));
    let code = click(app.clone(), "v reads the code", 3);
    assert!(code.reader.is_some());

    let area = |app: &App, window| {
        let places = windows::places(app);
        let placed = places.iter().find(|placed| placed.window == window);
        placed.unwrap().area
    };
    let drag = |app: &App, from: Position, to: Position| {
        let actions = [Action::Click(from), Action::Drag(to), Action::Release];
        press(app.clone(), &actions)
    };
    let stage = windows::stage(&app);
    let line = Position::new(stage.right(), stage.y + 20);
    let to = Position::new(line.x - 10, line.y);
    let wide = drag(&app, line, to);
    assert_eq!(windows::stage(&wide).width, stage.width - 10);
    assert_eq!(
        area(&wide, Window::Details).width,
        area(&app, Window::Details).width + 10
    );
    // Past the limit it stops there, and comes back at once.
    let far = drag(&wide, to, Position::new(2, line.y));
    let least = windows::stage(&far);
    assert!(least.width >= 44);
    let from = Position::new(least.right(), line.y);
    let back = drag(&far, from, line);
    assert_eq!(windows::stage(&back), stage);

    let details = area(&app, Window::Details);
    let below = Position::new(details.x + 4, details.bottom());
    let tall = drag(&app, below, Position::new(below.x, below.y + 3));
    assert_eq!(area(&tall, Window::Details).height, details.height + 3);
    // Once released, the pointer moves nothing.
    let later = press(tall.clone(), &[Action::Drag(line)]);
    assert_eq!(windows::places(&later), windows::places(&tall));
}

#[test]
fn any_click_is_safe_at_any_size() {
    let app = shop("mouse-anywhere");
    let states = [
        vec![],
        vec![Action::Enter],
        vec![Action::Enter, Action::ShowPlace],
        vec![Action::Enter, Action::ShowImports],
        vec![Action::Enter, Action::ShowContents],
        vec![Action::Move(Direction::Left)],
        vec![Action::Move(Direction::Left), Action::Enter],
        vec![Action::ShowReading],
        vec![Action::OpenGit],
        vec![Action::ToggleHelp],
        vec![Action::StartSearch],
        vec![Action::OpenReader],
        vec![Action::ChooseWindow],
    ];
    for size in [
        Size::new(20, 5),
        MIN_SIZE,
        Size::new(131, 31),
        Size::new(200, 60),
    ] {
        for actions in &states {
            let app = press(app.clone(), actions);
            let app = app::resized(app, size);
            for y in (0..size.height).step_by(3) {
                for x in (0..size.width).step_by(7) {
                    let pointer = Position::new(x, y);
                    let to = Position::new(size.width - x, size.height - y);
                    press(app.clone(), &[Action::Click(pointer), Action::Drag(to)]);
                }
            }
        }
    }
}

#[test]
fn quitting_is_a_command() {
    let type_in = |mut app: App, text: &str| {
        let mut effects = Vec::new();
        for letter in text.chars() {
            let code = match letter {
                '\r' => KeyCode::Enter,
                letter => KeyCode::Char(letter),
            };
            let action = keymap::action_for(&app, KeyEvent::from(code)).unwrap();
            let (next, more) = app::update(app, action);
            app = next;
            effects.extend(more);
        }
        (app, effects.contains(&Effect::Quit))
    };
    let app = shop("mouse-quit");
    let (alone, quits) = type_in(app.clone(), "q");
    assert_eq!((alone.notice.as_deref(), quits), (Some(":q quits"), false));
    assert!(rows(&type_in(app.clone(), ":q").0)[41].contains(":q█"));
    assert!(type_in(app.clone(), ":q\r").1);
    assert!(type_in(App::default(), ":q\r").1);
    // What is open closes first.
    let list = press(app.clone(), &[Action::ShowReading]);
    let (closed, quits) = type_in(list.clone(), ":q\r");
    assert_eq!((closed.panel, quits), (None, false));
    assert!(type_in(list, ":qa\r").1);
    let code = press(open_hub(app.clone()), &[Action::OpenReader]);
    let (closed, quits) = type_in(code.clone(), ":q\r");
    assert_eq!((closed.reader, quits), (None, false));
    assert!(type_in(code, ":qa\r").1);
    let (other, quits) = type_in(app.clone(), ":42\r");
    assert!(!quits && other.notice.unwrap().contains("works in the code"));
    let (cancelled, _) = type_in(app.clone(), ":q");
    let cancelled = press(cancelled, &[Action::Back, Action::Move(Direction::Up)]);
    assert_eq!(cancelled.command, None);
    let clicked = at(find(&app, ":q  quit"), 0);
    assert!(app::update(app, clicked).1.contains(&Effect::Quit));
}
