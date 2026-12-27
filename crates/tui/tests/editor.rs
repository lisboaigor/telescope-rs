//! `o` and `e`, without an editor: what is asked for, and what is done with the answers.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::Arc;

use ratatui::layout::Size;
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::{Languages, Location};
use telescope_rs_core::{query, scan};
use telescope_rs_editor::Editor;
use telescope_rs_tui::action::Action;
use telescope_rs_tui::app::{self, editor};
use telescope_rs_tui::state::{App, Effect, Screen};

#[path = "../../core/tests/common/shop.rs"]
mod shop;

fn neovim() -> Option<Editor> {
    let address = PathBuf::from("/socket");
    Some(Editor::Neovim { address })
}

fn open(editor: Option<Editor>) -> App {
    let root = shop::create();
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let app = App {
        size: Size::new(150, 42),
        editor,
        ..App::default()
    };
    app::receive(app, Event::ProjectReady(Arc::new(project))).0
}

fn place(app: &App, path: &str, line: u32) -> Location {
    Location {
        path: app.project.as_ref().unwrap().root.join(path),
        line,
        column: 1,
    }
}

fn notice(app: &App) -> &str {
    app.notice.as_deref().unwrap_or_default()
}

const CART: &str = "src/checkout/cart/cartStore.ts";

#[test]
fn the_cursor_of_the_editor_takes_the_explorer_to_its_file() {
    let app = open(neovim());
    let (app, effects) = app::update(app, Action::FollowEditor);
    assert_eq!(effects, [Effect::AskCursor]);

    let there = place(&app, CART, 13);
    let (app, _) = editor::follow(app, Ok(Some(there.clone())));
    let project = app.project.clone().unwrap();
    let file = query::file_at(&project, &there.path).unwrap();
    let Screen::Folders { focus, .. } = app.screen else {
        panic!("{:?}", app.screen);
    };
    assert_eq!(query::Hit::from(focus), query::Hit::File(file));
    assert_eq!(notice(&app), format!("the cursor is at {CART}:13"));
    // `Esc` comes back.
    let back = app::update(app.clone(), Action::Back).0;
    assert!(matches!(back.screen, Screen::Map { .. }));

    // And `o` opens what is in focus.
    let (_, effects) = app::update(app.clone(), Action::OpenInEditor);
    assert_eq!(
        effects.first(),
        Some(&Effect::OpenInEditor(place(&app, CART, 1)))
    );

    // Inside of a file, it stays inside.
    let inside = app::update(app, Action::ShowContents).0;
    let other = place(&inside, "src/core/domain/money.ts", 1);
    let (followed, _) = editor::follow(inside, Ok(Some(other)));
    assert!(matches!(followed.screen, Screen::Contents { .. }));
}

#[test]
fn what_cannot_be_done_is_said() {
    let app = open(None);
    for action in [Action::OpenInEditor, Action::FollowEditor] {
        let (next, effects) = app::update(app.clone(), action);
        assert!(effects.is_empty() && notice(&next).starts_with("no editor"));
    }
    let code = open(Some(Editor::VsCode));
    let (next, effects) = app::update(code, Action::FollowEditor);
    assert!(effects.is_empty() && notice(&next).starts_with("VS Code"));

    let app = open(neovim());
    let screen = app.screen.clone();
    for (answer, expected) in [
        (Ok(None), "the editor is on no file"),
        (Err("nvim failed: no".into()), "nvim failed: no"),
        (
            Ok(Some(Location {
                path: "/elsewhere".into(),
                line: 1,
                column: 1,
            })),
            "/elsewhere is not in this project",
        ),
    ] {
        let (next, _) = editor::follow(app.clone(), answer);
        assert_eq!((notice(&next), &next.screen), (expected, &screen));
    }
}
