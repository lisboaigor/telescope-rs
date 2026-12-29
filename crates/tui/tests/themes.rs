//! Themes: the files of the user, the list to choose one and what is kept of the choice.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Size;
use ratatui::style::Color;
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::Languages;
use telescope_rs_core::{query, scan, source};
use telescope_rs_tui::action::{Action, Direction};
use telescope_rs_tui::app::{self, themes};
use telescope_rs_tui::state::dialogs::Tone;
use telescope_rs_tui::state::{App, ColumnFocus, Effect, Screen};
use telescope_rs_tui::theme::file::{self, Entry};
use telescope_rs_tui::theme::{self, NEON, Theme};
use telescope_rs_tui::{keymap, settings, view};

const DOWN: Action = Action::Move(Direction::Down);

/// `name` must be unique: the tests run at the same time.
fn create(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    for (path, content) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    root
}

fn press(app: App, actions: &[Action]) -> App {
    let actions = actions.iter();
    actions.fold(app, |app, &action| app::update(app, action).0)
}

fn render(app: &App) -> Buffer {
    let backend = TestBackend::new(app.size.width, app.size.height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| view::draw(frame, app)).unwrap();
    terminal.backend().buffer().clone()
}

/// A project of two modules, with the code of a file on the screen.
fn project(name: &str) -> App {
    let root = create(
        name,
        &[
            ("a/package.json", r#"{ "name": "a" }"#),
            (
                "a/one.ts",
                "import '../b/two';\n// Says.\nexport class A { b = 'c' + 1; }\n",
            ),
            ("b/package.json", r#"{ "name": "b" }"#),
            ("b/two.ts", "export function two(): number { return 2; }\n"),
        ],
    );
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let app = App {
        size: Size::new(150, 42),
        churn_days: 90,
        theme_name: theme::DEFAULT.into(),
        ..App::default()
    };
    let app = app::receive(app, Event::ProjectReady(Arc::new(project))).0;
    let path = root.join("a/one.ts");
    let read = source::read(&Languages::default(), &path).map_err(|error| error.to_string());
    app::receive_source(app, path, read)
}

/// The same project, on the file whose code is known.
fn on_file(app: App) -> App {
    let file = query::file_at(app.project.as_ref().unwrap(), Path::new("a/one.ts")).unwrap();
    let screen = Screen::FileColumns {
        file,
        focus: ColumnFocus::Middle,
    };
    App { screen, ..app }
}

fn named(entries: &[Entry], name: &str) -> Theme {
    let entry = entries.iter().find(|entry| entry.name == name).unwrap();
    entry.theme.clone().unwrap()
}

#[test]
fn a_file_says_only_what_changes() {
    let folder = create(
        "themes-inherit",
        &[
            (
                "mine.toml",
                "inherits = 'nord'\ntext = '#ffffff'\ncard = 'night'\n[palette]\nnord8 = '#010203'",
            ),
            ("nord.toml", "inherits = 'nord'\ndim = '#111111'"),
            ("bare.toml", "outgoing = '#222222'"),
        ],
    );
    let white = Color::Rgb(0xff, 0xff, 0xff);
    let nord = file::load(None, "nord").unwrap();
    // The file of the user comes first, and may start from the one of the program.
    let own = file::load(Some(&folder), "nord").unwrap();
    let dim = Color::Rgb(0x11, 0x11, 0x11);
    // The comments follow it: the theme does not say otherwise.
    let comment = dim;
    assert_eq!(
        own,
        Theme {
            dim,
            comment,
            ..nord
        }
    );

    let mine = file::load(Some(&folder), "mine").unwrap();
    assert_eq!((mine.text, mine.dim), (white, dim));
    // The palette of the parent can be used, and changed.
    assert_eq!(mine.card, nord.window);
    assert_eq!(mine.focus, Color::Rgb(1, 2, 3));
    assert_eq!(mine.function, mine.focus);

    let bare = file::load(Some(&folder), "bare").unwrap();
    assert_eq!(bare.text, NEON.text);
    // The code follows the interface, if it is not said.
    assert_eq!(bare.type_name, bare.outgoing);
}

#[test]
fn a_wrong_file_says_what_is_wrong() {
    let folder = create(
        "themes-wrong",
        &[
            ("typo.toml", "txet = '#ffffff'"),
            ("color.toml", "text = 'withe'"),
            ("palette.toml", "[palette]\nred = 'red'"),
            ("number.toml", "text = 1"),
            ("syntax.toml", "text = '#ffffff'\ndim = \n"),
            ("orphan.toml", "inherits = 'nobody'"),
            ("one.toml", "inherits = 'other'"),
            ("other.toml", "inherits = 'one'"),
        ],
    );
    for (name, expected) in [
        ("typo", "the theme `typo` has an unknown key, `txet`"),
        ("color", "the theme `color` has no valid color in `text`"),
        (
            "palette",
            "the theme `palette` has no valid color in `palette.red`",
        ),
        ("number", "the theme `number` has no valid color in `text`"),
        ("syntax", "the theme `syntax` is not valid, on line 2"),
        ("orphan", "there is no theme `nobody`"),
        ("one", "the theme `one` inherits from itself"),
        ("../themes-wrong/typo", "there is no theme"),
    ] {
        let error = file::load(Some(&folder), name).unwrap_err().to_string();
        assert!(error.starts_with(expected), "{error}");
    }
    // The others can still be chosen.
    let entries = file::list(Some(&folder));
    let usable = entries.iter().filter(|entry| entry.theme.is_ok()).count();
    assert_eq!(
        (entries.len() - usable, usable),
        (8, file::list(None).len())
    );
}

#[test]
fn the_list_shows_each_theme_before_choosing() {
    let folder = create(
        "themes-list",
        &[
            ("aaa.toml", "text = 'no'"),
            ("nice.toml", "text = '#ffffff'"),
        ],
    );
    let entries = file::list(Some(&folder));
    let app = project("themes-list-project");
    let key = keymap::action_for(&app, KeyEvent::from(KeyCode::Char('T'))).unwrap();
    let (app, effects) = app::update(app, key);
    assert_eq!(effects, [Effect::ReadThemes]);
    let opened = themes::receive(app, entries.clone());
    assert_eq!(opened.theme, NEON);

    let screen = opened.screen.clone();
    let tried = press(opened, &[DOWN]);
    assert_ne!(tried.theme, NEON);
    let find = "/nice"
        .chars()
        .map(|key| KeyEvent::from(KeyCode::Char(key)));
    let tried = find.fold(tried, |app, key| {
        let action = keymap::action_for(&app, key).unwrap();
        press(app, &[action])
    });
    assert_eq!(tried.picker.as_ref().unwrap().rows.len(), 1);
    assert_eq!(tried.theme, named(&entries, "nice"));
    // Nothing has this name: the last colors stay, and there is nothing to keep.
    let none = press(tried.clone(), &[Action::SearchInput('!'), Action::Enter]);
    assert_eq!(
        (none.theme, none.theme_name.as_str()),
        (tried.theme, "neon")
    );
    render(&none);
    // The first `Esc` is for what was typed, and the focus stays.
    let tried = press(tried, &[Action::Back]);
    let groups = tried.picker.as_ref().unwrap().rows.len();
    assert!(groups > 1 && groups < entries.len());
    assert_eq!(
        (&tried.screen, tried.theme_name.as_str()),
        (&screen, "neon")
    );
    let cancelled = press(tried.clone(), &[Action::Back]);
    assert_eq!((cancelled.theme, cancelled.picker), (NEON, None));

    let (chosen, effects) = app::update(tried.clone(), Action::Enter);
    assert_eq!(chosen.theme, named(&entries, "nice"));
    assert_eq!((chosen.picker, chosen.theme_name.as_str()), (None, "nice"));
    assert_eq!(effects, [Effect::SaveTheme("nice".into())]);

    // One that cannot be used is never in focus.
    let first = press(tried, &[Action::Edge(false)]);
    assert_eq!(first.theme, named(&entries, "acid"));
}

#[test]
fn a_group_is_chosen_before_its_theme() {
    let entries = file::list(None);
    let app = project("themes-groups");
    let app = App {
        theme_name: "gruvbox-light".into(),
        ..app
    };
    let opened = themes::receive(app, entries.clone());
    // On the group of the current theme, and with its colors.
    let picker = opened.picker.as_ref().unwrap();
    assert!(picker.group.is_none());
    assert_eq!(opened.theme, named(&entries, "gruvbox-light"));
    render(&opened);

    // A light theme opens the light ones, and walking stays among them.
    assert_eq!(picker.tone, Tone::Light);
    let walked = [Action::Edge(false), Action::Edge(true), DOWN];
    for action in walked {
        assert!(press(opened.clone(), &[action]).theme.is_light());
    }
    let dark = press(opened.clone(), &[Action::CycleFolder(true)]);
    let picker = dark.picker.as_ref().unwrap();
    assert_eq!(picker.tone, Tone::Dark);
    assert!(!dark.theme.is_light());
    // The focus stays on the group.
    let entered = press(dark, &[Action::Enter]);
    assert_eq!(entered.picker.unwrap().group.as_deref(), Some("gruvbox"));

    let inside = press(opened.clone(), &[Action::Enter]);
    let picker = inside.picker.as_ref().unwrap();
    assert_eq!(picker.group.as_deref(), Some("gruvbox"));
    assert!(picker.rows.len() > 1 && picker.rows.len() < 10);
    render(&inside);
    let tried = press(inside, &[Action::Edge(false)]);
    assert_eq!(tried.theme, named(&entries, "gruvbox-light"));
    let tried = press(tried, &[Action::Edge(true)]);
    assert_eq!(tried.theme, named(&entries, "gruvbox-light-soft"));

    // Back to the groups, and only from there out of the list.
    let groups = press(tried.clone(), &[Action::Back]);
    let picker = groups.picker.as_ref().unwrap();
    assert!(picker.group.is_none());
    assert_eq!(groups.theme, named(&entries, "gruvbox-light"));
    let cancelled = press(groups, &[Action::Back]);
    assert_eq!((cancelled.theme, cancelled.picker), (NEON, None));

    let (chosen, effects) = app::update(tried, Action::Enter);
    assert_eq!(chosen.theme_name, "gruvbox-light-soft");
    assert_eq!(effects, [Effect::SaveTheme("gruvbox-light-soft".into())]);
}

/// The kind comes from the background, and it has to agree with what the names say.
#[test]
fn the_names_and_the_colors_agree_on_what_is_light() {
    for entry in file::list(None) {
        let words: Vec<&str> = entry.name.split('-').collect();
        let theme = entry.theme.unwrap();
        for (word, is_light) in [("light", true), ("dark", false)] {
            if words.contains(&word) {
                assert_eq!(theme.is_light(), is_light, "{}", entry.name);
            }
        }
    }
}

#[test]
fn the_list_opens_over_the_code() {
    let app = press(on_file(project("themes-code")), &[Action::OpenReader]);
    assert!(app.reader.is_some());
    // `T` alone is a motion there, as in Neovim.
    let keys = ['g', 'T'].map(|letter| KeyEvent::from(KeyCode::Char(letter)));
    let waiting = press(app.clone(), &[keymap::action_for(&app, keys[0]).unwrap()]);
    let key = keymap::action_for(&waiting, keys[1]);
    assert_eq!(key, Some(Action::ShowThemes));
    let app = press(themes::receive(app, file::list(None)), &[DOWN]);
    // `j` walks through the themes, and not through the code.
    let (reader, theme) = (app.reader.clone(), app.theme);
    let key = keymap::action_for(&app, KeyEvent::from(KeyCode::Char('j'))).unwrap();
    let app = press(app, &[key]);
    assert_eq!(app.reader, reader);
    assert_ne!(app.theme, theme);
    let closed = press(app, &[Action::Back]);
    assert!(closed.reader.is_some());
}

#[test]
fn nothing_keeps_the_colors_of_another_theme() {
    let app = on_file(project("themes-drawing"));
    let latte = file::load(None, "catppuccin-latte").unwrap();
    let neon = [
        NEON.text,
        NEON.dim,
        NEON.soft,
        NEON.faint,
        NEON.focus,
        NEON.outgoing,
        NEON.incoming,
        NEON.cycle,
        NEON.ok,
        NEON.background,
        NEON.grid,
        NEON.card,
        NEON.card_focus,
        NEON.window,
    ];
    let screens: [&[Action]; 11] = [
        &[Action::Back],
        &[Action::ShowImports],
        &[Action::ShowPlace],
        &[Action::ShowContents],
        &[Action::StartSearch, Action::SearchInput('o')],
        &[Action::ShowReading],
        &[Action::ShowImpact],
        &[Action::ToggleHelp],
        &[Action::OpenReader],
        &[Action::ChooseWindow],
        &[Action::ChooseWindow, Action::PushWindow(Direction::Left)],
    ];
    for actions in screens {
        let app = App {
            theme: latte,
            ..press(app.clone(), actions)
        };
        let listed = themes::receive(app.clone(), file::list(None));
        for cell in &render(&app).content {
            let found = neon.contains(&cell.fg) || neon.contains(&cell.bg);
            assert!(!found, "{actions:?}: {cell:?}");
        }
        render(&listed);
    }
}

#[test]
fn every_theme_works_with_256_colors_and_at_any_size() {
    let app = project("themes-sizes");
    let entries = file::list(None);
    // They are many, and do not depend on each other.
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for own in entries.chunks(entries.len().div_ceil(cores)) {
            let (app, entries) = (&app, &entries);
            scope.spawn(move || works_with_256_colors(app, entries, own));
        }
    });
}

fn works_with_256_colors(app: &App, entries: &[Entry], own: &[Entry]) {
    for entry in own {
        let app = App {
            theme_name: entry.name.clone(),
            few_colors: true,
            ..themes::receive(app.clone(), entries.to_vec())
        };
        let app = App {
            theme: entry.theme.clone().unwrap(),
            ..app
        };
        let is_24_bit = |color| matches!(color, Color::Rgb(..));
        for cell in &render(&app).content {
            assert!(!is_24_bit(cell.fg) && !is_24_bit(cell.bg));
            let is_drawn = !matches!(cell.symbol(), " " | "·");
            // Those of the samples are of other themes.
            assert!(
                !is_drawn || cell.symbol() == "■" || cell.fg != cell.bg,
                "{}: {cell:?}",
                entry.name
            );
        }
        // The deepest plane is a single surface: the grid is only on it.
        let closed = render(&App {
            picker: None,
            ..app.clone()
        });
        let [top, bottom] = [0, 41].map(|y| closed[(0, y)].bg);
        assert_eq!(top, bottom, "{}", entry.name);
        assert_eq!(closed[(3, 21)].bg, top, "{}", entry.name);
        for (width, height) in [(0, 0), (99, 29), (100, 30), (300, 80)] {
            render(&App {
                size: Size::new(width, height),
                ..app.clone()
            });
        }
    }
}

#[test]
fn only_the_theme_changes_in_the_settings() {
    let folder = create("themes-settings", &[]);
    let file = folder.join("inner/config.toml");
    assert_eq!(settings::theme(&file).unwrap(), None);
    settings::save_theme(&file, "nord").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "theme = \"nord\"\n");

    for (old, new) in [
        (
            "# Mine\ntheme='a' # b\n\n[x]\ntheme = 1\n",
            "# Mine\ntheme = \"nord\"\n\n[x]\ntheme = 1\n",
        ),
        (
            "themes = 1\n[x]\ntheme = 1\n",
            "theme = \"nord\"\nthemes = 1\n[x]\ntheme = 1\n",
        ),
    ] {
        fs::write(&file, old).unwrap();
        settings::save_theme(&file, "nord").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), new);
        assert_eq!(settings::theme(&file).unwrap().as_deref(), Some("nord"));
    }

    // What cannot be understood is left alone.
    for wrong in ["theme = \n", "a = \"\"\"\ntheme = 1\n\"\"\"\n"] {
        fs::write(&file, wrong).unwrap();
        assert!(settings::save_theme(&file, "nord").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), wrong);
    }
    let left = fs::read_dir(file.parent().unwrap()).unwrap().count();
    assert_eq!(left, 1);
}

#[test]
fn the_format_is_kept_beside_the_theme() {
    let file = create("themes-format", &[]).join("config.toml");
    // The graph is how the program starts.
    assert!(settings::graph(&file).unwrap());
    settings::save_theme(&file, "nord").unwrap();
    settings::save_graph(&file, true).unwrap();
    settings::save_graph(&file, false).unwrap();
    assert!(!settings::graph(&file).unwrap());
    assert_eq!(settings::theme(&file).unwrap().as_deref(), Some("nord"));
    assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 2);
    fs::write(&file, "graph = 1\n").unwrap();
    assert!(settings::graph(&file).is_err());
}

#[cfg(unix)]
// A symbolic link needs a permission on Windows that a user does not have.
#[cfg(unix)]
#[test]
fn a_linked_file_stays_a_link() {
    let folder = create("themes-link", &[("dotfiles/config.toml", "")]);
    let link = folder.join("config.toml");
    std::os::unix::fs::symlink(folder.join("dotfiles/config.toml"), &link).unwrap();
    settings::save_theme(&link, "nord").unwrap();
    assert!(link.is_symlink());
    let kept = fs::read_to_string(folder.join("dotfiles/config.toml")).unwrap();
    assert_eq!(kept, "theme = \"nord\"\n");
}
