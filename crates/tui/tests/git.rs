//! Who changed what, from the keys to the screen, with a real repository.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Size};
use telescope_rs_core::explorer::Event;
use telescope_rs_core::model::Languages;
use telescope_rs_core::review::actions::{Run, State};
use telescope_rs_core::{query, scan, source};
use telescope_rs_tui::action::{Action, Direction};
use telescope_rs_tui::app::git;
use telescope_rs_tui::app::{self};
use telescope_rs_tui::ask::{self, Answer, List, Reply, Request, Shown, Tab};
use telescope_rs_tui::keymap;
use telescope_rs_tui::state::{App, ColumnFocus, Effect, Screen};
use telescope_rs_tui::view;

const DOWN: Action = Action::Move(Direction::Down);
const UP: Action = Action::Move(Direction::Up);
const RIGHT: Action = Action::Move(Direction::Right);

fn run(root: &Path, author: &str, arguments: &[&str]) {
    let output = Command::new("git")
        .args(["-c", &format!("user.name={author}")])
        .args(["-c", "user.email=test@example.com"])
        .args(arguments)
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// Two commits by two people, and a line that is not committed. `name` must be unique.
fn repository(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(root.join("src/cart")).unwrap();
    let write = |path: &str, text: &str| fs::write(root.join(path), text).unwrap();
    write("src/cart/cart.ts", "const a = 1;\nconst b = 2;\n");
    write("src/cart/about.ts", "");
    run(&root, "Ana", &["init", "-q"]);
    run(&root, "Ana", &["add", "."]);
    run(&root, "Ana", &["commit", "-q", "-m", "Create the cart"]);
    write("src/cart/about.ts", "const z = 1;\n");
    write("src/cart/cart.ts", "const a = 1;\nconst b = 3;\n");
    let message = "Fix the total\n\nIt was wrong.";
    run(&root, "Bia", &["commit", "-q", "-a", "-m", message]);
    write(
        "src/cart/cart.ts",
        "const a = 1;\nconst b = 3;\nconst mine = 1;\n",
    );
    root
}

/// The file `cart.ts` in focus, among its folders.
fn open(root: &Path) -> App {
    let project = Arc::new(scan::scan(root, 90, &Languages::default(), |_| {}).unwrap());
    let file = query::file_at(&project, Path::new("src/cart/cart.ts")).unwrap();
    let app = App {
        size: Size::new(150, 42),
        churn_days: 90,
        now: i64::MAX / 2,
        ..App::default()
    };
    let mut app = app::receive(app, Event::ProjectReady(project.clone())).0;
    app.now = project.history[0].commit.time + 2 * 60 * 60;
    app.screen = Screen::Level {
        focus: app.levels.as_ref().unwrap().of(query::Hit::File(file)),
        at: ColumnFocus::Middle,
        pin: None,
    };
    app
}

/// Applies the actions as the main loop does, with git and the files answering at once.
fn press(app: App, actions: &[Action]) -> App {
    actions.iter().fold(app, |app, &action| {
        let (app, effects) = app::update(app, action);
        answer(app, effects)
    })
}

fn answer(mut app: App, effects: Vec<Effect>) -> App {
    let root = app.project.as_ref().unwrap().root.clone();
    for effect in effects {
        app = match effect {
            Effect::AskGit(request) => {
                git::receive(app, ask::ask(&root, &Languages::default(), request)).0
            }
            Effect::ReadSource(path) => {
                let text =
                    source::read(&Languages::default(), &path).map_err(|error| error.to_string());
                app::receive_source(app, path, text)
            }
            _ => app,
        };
    }
    app
}

fn type_in(app: App, text: &str) -> App {
    let letters: Vec<_> = text.chars().map(Action::SearchInput).collect();
    press(app, &letters)
}

fn screen(app: &App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(app.size.width, app.size.height)).unwrap();
    terminal.draw(|frame| view::draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let row = |y| {
        (0..app.size.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>()
    };
    (0..app.size.height).map(row).collect::<Vec<_>>().join("\n")
}

fn assert_shows(app: &App, texts: &[&str]) {
    let screen = screen(app);
    for text in texts {
        assert!(
            screen.contains(text),
            "“{text}” is not on the screen:\n{screen}"
        );
    }
}

#[test]
fn details_say_who_was_there_last() {
    let app = open(&repository("git-details"));
    // On the screen itself, and in the window when it fits.
    assert_shows(&app, &["Bia, 2 hours ago · Fix the total"]);
    let app = app::resized(app, Size::new(200, 42));
    assert_shows(
        &app,
        &["Bia, 2 hours ago · Fix the total", "by Ana 1, Bia 1"],
    );
}

#[test]
fn history_leads_to_the_changes_and_to_the_file() {
    let app = open(&repository("git-history"));
    let history = press(app, &[Action::ShowHistory]);
    assert_shows(
        &history,
        &[
            "History of src/cart/cart.ts",
            "2 commits · by Ana 1, Bia 1",
            "+1 −1 · Bia · 2 hours ago",
            "Create the cart",
        ],
    );
    let commit = press(history.clone(), &[Action::Enter]);
    assert_shows(
        &commit,
        &[
            "COMMIT",
            "Fix the total",
            "2 files · +2 −1",
            "It was wrong.",
            "▪ src/cart/cart.ts",
            "− const b = 2;",
            "2 + const b = 3;",
        ],
    );
    // It starts at the file it came from, although it is not the first one.
    let row = commit.commit.as_ref().unwrap().line;
    let first = press(commit.clone(), &[Action::NextSymbol(false)]);
    assert!(first.commit.as_ref().unwrap().line < row);
    let again = press(first.clone(), &[Action::NextSymbol(true)]);
    assert_eq!(again.commit, commit.commit);

    // `Esc` goes back to the list, and `Enter` to the file of the row.
    let back = press(commit, &[Action::Back]);
    assert_eq!(back.panel, history.panel);
    let there = press(first, &[Action::Enter]);
    assert!(there.commit.is_none() && there.panel.is_none());
    assert_shows(&there, &["▶ about.ts"]);
}

#[test]
fn each_line_says_who_changed_it() {
    let app = press(open(&repository("git-blame")), &[Action::OpenReader]);
    assert_shows(&app, &["const a = 1;   Ana, 2 hours ago · Create the cart"]);
    let second = press(app.clone(), &[DOWN]);
    assert_shows(
        &second,
        &["const b = 3;   Bia, 2 hours ago · Fix the total"],
    );
    let mine = press(second.clone(), &[DOWN]);
    assert_shows(&mine, &["const mine = 1;   not committed yet"]);
    assert_shows(
        &press(mine, &[Action::ShowCommit]),
        &["this line is not committed yet"],
    );

    let all = press(app, &[Action::ToggleBlame]);
    assert_shows(&all, &["Ana    ", "Bia    ", "not committed "]);
    let commit = press(second.clone(), &[Action::ShowCommit]);
    assert_shows(&commit, &["Fix the total", "− const b = 2;"]);
    // Back to the same line of the code.
    assert_eq!(press(commit, &[Action::Back]).reader, second.reader);

    // The history of the file covers the code, and leaves it as it was.
    let history = press(second.clone(), &[Action::ShowHistory]);
    assert_shows(&history, &["History of src/cart/cart.ts"]);
    let back = press(history, &[Action::NextSymbol(true), Action::Back]);
    assert_eq!((back.panel, back.reader), (None, second.reader));
}

#[test]
fn late_and_missing_answers_do_no_harm() {
    let root = repository("git-late");
    let app = open(&root);
    let (waiting, effects) = app::update(app.clone(), Action::ShowHistory);
    let request = Request::List(List::Commits(ask::about("src/cart/cart.ts".into())));
    assert!(effects.contains(&Effect::AskGit(request.clone())));
    assert_shows(&waiting, &["asking git…"]);
    // The user has moved on: the list does not open over something else.
    let moved = app::update(waiting, DOWN).0;
    assert!(
        git::receive(moved, ask::ask(&root, &Languages::default(), request))
            .0
            .panel
            .is_none()
    );

    // While git has not answered, it is not asked again.
    let (reading, effects) = app::update(app, Action::OpenReader);
    let is_blame = |effect: &Effect| matches!(effect, Effect::AskGit(Request::Blame(..)));
    assert!(effects.iter().any(is_blame));
    let (reading, effects) = app::update(reading, DOWN);
    assert!(!effects.iter().any(is_blame));
    let early = press(reading, &[Action::ShowCommit]);
    assert_shows(&early, &["git has not answered yet"]);

    // Outside of a repository.
    fs::rename(root.join(".git"), root.join("not-git")).unwrap();
    let alone = Command::new("git")
        .arg("status")
        .current_dir(&root)
        .output();
    if alone.unwrap().status.success() {
        return; // The test folder is inside of another repository.
    }
    let app = press(open(&root), &[Action::ShowHistory]);
    assert_shows(&app, &["git: not a git repository"]);
}

#[test]
fn the_commit_draws_at_every_size() {
    let app = press(
        open(&repository("git-sizes")),
        &[Action::ShowHistory, Action::Enter, Action::Edge(true)],
    );
    for width in [0, 1, 99, 100, 150, 300] {
        for height in [0, 1, 29, 30, 60] {
            screen(&App {
                size: Size::new(width, height),
                ..app.clone()
            });
        }
    }
    let outside = Action::Click(Position::new(0, 41));
    assert!(press(app, &[outside]).commit.is_none());
}

#[test]
fn people_lead_to_their_commits_and_back() {
    let app = open(&repository("git-people"));
    let people = press(app.clone(), &[Action::ShowPeople]);
    assert_shows(
        &people,
        &["People of src/cart/cart.ts", "2 people · 2 commits", "50%"],
    );
    // The last of the two, by name.
    let bia = press(people.clone(), &[DOWN, Action::Enter]);
    assert_shows(
        &bia,
        &[
            "Commits of Bia in src/cart/cart.ts",
            "1 commit · by Bia 1",
            "Fix the total",
        ],
    );
    let commit = press(bia.clone(), &[Action::Enter]);
    assert_shows(&commit, &["It was wrong."]);
    let back = press(commit, &[Action::Back, Action::Back]);
    let selected = back
        .panel
        .as_ref()
        .map(|panel| (panel.title.clone(), panel.selected));
    assert_eq!(selected, Some(("People of src/cart/cart.ts".into(), 1)));
    assert!(press(back, &[Action::Back]).panel.is_none());

    // The same key again widens it, and narrows it back; the other one keeps the subject.
    let all = press(people, &[Action::ShowPeople]);
    assert_shows(&all, &["People of the project"]);
    let history = press(all.clone(), &[Action::ShowHistory]);
    assert_shows(&history, &["History of the project"]);
    let narrow = press(all, &[Action::ShowPeople]);
    assert_shows(&narrow, &["People of src/cart/cart.ts"]);
}

#[test]
fn the_git_dialog_has_every_view() {
    let root = repository("git-dialog");
    run(&root, "Ana", &["tag", "v1"]);
    run(&root, "Ana", &["branch", "old", "HEAD~1"]);
    let mut app = press(open(&root), &[Action::OpenGit]);
    for (tab, texts) in [
        (Tab::Graph, ["● ", "Fix the total"]),
        (Tab::Changes, ["1 file not committed", "src/cart/cart.ts"]),
        (Tab::Branches, ["2 local branches", "old"]),
        (Tab::Remotes, ["Remotes", "none"]),
        (Tab::Tags, ["1 tag", "v1"]),
        (Tab::Stashes, ["Stashes", "nothing was put aside"]),
        (
            Tab::Worktrees,
            ["1 folder with this repository", "git-dialog"],
        ),
        (Tab::People, ["2 people", "Bia"]),
        // Without a remote there is nothing to list, with `gh` or without: no network is used.
        (Tab::Pulls, ["PRs", "gh"]),
        (Tab::Actions, ["Actions", "gh"]),
        // Only read when asked.
        (Tab::Trend, ["Read the last 8 weeks", "it takes a while"]),
    ] {
        assert_eq!(app.tab, tab);
        assert_shows(&app, &texts);
        app = press(app, &[RIGHT]);
    }
    // Around, and it opens again where it was left.
    assert_eq!(app.tab, Tab::Graph);
    let app = press(app, &[RIGHT, Action::Back, Action::OpenGit]);
    assert_eq!(app.tab, Tab::Changes);
    let changes = press(app, &[Action::Enter]);
    assert_shows(&changes, &["What is not committed", "3 + const mine = 1;"]);

    // A branch leads to its commits, and is compared with the current one.
    let branches = press(changes, &[Action::Back, RIGHT]);
    let row = branches.panel.as_ref().unwrap().rows.iter();
    let old = row
        .clone()
        .position(|row| row.marks.iter().any(|mark| mark.text == "old"))
        .unwrap();
    let branches = press(branches, &vec![DOWN; old]);
    let commits = press(branches.clone(), &[Action::Enter]);
    assert_shows(&commits, &["Commits of old", "1 commit"]);
    let compared = press(branches, &[Action::Compare]);
    assert_shows(
        &compared,
        &[
            "1 commit only here · 0 commits only there",
            "Only on this branch",
            "Files changed here",
        ],
    );
    let back = press(compared, &[Action::Back]);
    assert_eq!(back.panel.unwrap().tab, Some(Tab::Branches));
}

#[test]
fn commits_are_searched_from_a_list() {
    let app = press(
        open(&repository("git-search")),
        &[Action::ShowHistory, Action::StartSearch],
    );
    assert_shows(&app, &["@person"]);
    let found = press(type_in(app.clone(), "@bia"), &[Action::Enter]);
    assert_shows(&found, &["Commits by “bia”", "Fix the total"]);
    // Nothing found: the list below stays.
    let none = press(type_in(app, "nothing"), &[Action::Enter]);
    assert_shows(&none, &["no commit found", "History of src/cart/cart.ts"]);
}

#[test]
fn the_code_walks_through_its_versions() {
    let now = press(
        open(&repository("git-versions")),
        &[Action::OpenReader, DOWN],
    );
    // The line that is not committed is marked.
    assert_shows(&now, &["3▎ const mine = 1;"]);
    let last = press(now.clone(), &[Action::WalkRevisions(true)]);
    assert_shows(
        &last,
        &["version 2 of 2 · Bia, 2 hours ago", "const b = 3;", "of 2"],
    );
    let first = press(last.clone(), &[Action::WalkRevisions(true)]);
    assert_shows(
        &first,
        &["version 1 of 2 · Ana", "const b = 2;   Ana, 2 hours ago"],
    );
    let end = press(first.clone(), &[Action::WalkRevisions(true)]);
    assert_shows(&end, &["there is no older version", "version 1 of 2"]);
    // What this version changed is its commit.
    let changed = press(first, &[Action::ShowChanges]);
    assert!(matches!(
        &changed.commit.as_ref().unwrap().shown,
        Shown::Commit(_)
    ));
    assert_shows(&changed, &["Create the cart"]);

    let back = press(last, &[Action::WalkRevisions(false)]);
    assert_shows(&back, &["const mine = 1;"]);
    assert_shows(
        &press(back, &[Action::ShowChanges]),
        &["What is not committed"],
    );

    // The history of a line only has the commits that touched it.
    let line = press(now.clone(), &[Action::ShowLineHistory]);
    assert_shows(&line, &["History of src/cart/cart.ts:2", "2 commits"]);
    let above = press(now.clone(), &[UP, Action::ShowLineHistory]);
    assert_shows(&above, &["src/cart/cart.ts:1", "1 commit "]);
    let new = press(now, &[DOWN, Action::ShowLineHistory]);
    assert_shows(&new, &["this line is not committed yet"]);
}

#[test]
fn files_and_commits_open_on_the_site() {
    let root = repository("git-site");
    let app = press(open(&root), &[Action::OpenLink]);
    assert_shows(&app, &["the repository has no remote"]);
    run(
        &root,
        "Ana",
        &["remote", "add", "origin", "git@github.com:a/b.git"],
    );
    let link = |app: App| {
        let (app, effects) = app::update(app, Action::OpenLink);
        let request = effects.into_iter().find_map(|effect| match effect {
            Effect::AskGit(request @ Request::Link(_)) => Some(request),
            _ => None,
        });
        match git::receive(
            app,
            ask::ask(&root, &Languages::default(), request.unwrap()),
        )
        .1
        .pop()
        {
            Some(Effect::OpenLink(address)) => address,
            other => panic!("{other:?}"),
        }
    };
    let file = link(press(app.clone(), &[Action::OpenReader, DOWN]));
    assert!(file.starts_with("https://github.com/a/b/blob/"), "{file}");
    assert!(file.ends_with("/src/cart/cart.ts#L2"), "{file}");
    let commit = link(press(app, &[Action::ShowHistory, Action::Enter]));
    assert!(
        commit.starts_with("https://github.com/a/b/commit/"),
        "{commit}"
    );
}

#[test]
fn what_is_running_is_looked_at_again_while_its_list_is_open() {
    // `update` alone, so that nothing is really asked.
    let app = app::update(open(&repository("git-follow")), Action::OpenGit).0;
    let app = app::update(app, Action::Move(Direction::Left)).0;
    let app = app::update(app, Action::Move(Direction::Left)).0;
    assert_eq!(app.tab, Tab::Actions);
    let run = |state| Run {
        id: 1,
        title: "Build it".into(),
        workflow: "CI".into(),
        branch: "main".into(),
        state,
        time: 0,
    };
    let answer = |request, state| Answer {
        request,
        reply: Ok(Reply::Actions(vec![run(state)])),
    };
    let asked = Request::List(List::Actions(None));
    let (app, effects) = git::receive(app, answer(asked, State::Running));
    // Without a key being pressed.
    let [Effect::Follow(chain)] = effects[..] else {
        panic!("{effects:?}");
    };

    let (app, effects) = git::follow(app, chain);
    let again = Request::Follow(List::Actions(None));
    assert_eq!(
        effects,
        [Effect::Follow(chain), Effect::AskGit(again.clone())]
    );

    // Once everything is done, it is not asked any more; an older chain does nothing.
    let (app, _) = git::receive(app, answer(again, State::Passed));
    let (app, effects) = git::follow(app, chain);
    assert_eq!(effects, [Effect::Follow(chain)]);
    assert_eq!(git::follow(app.clone(), chain + 1).1, []);
    let (_, effects) = git::follow(app::update(app, Action::Back).0, chain);
    assert_eq!(effects, []);
}

#[test]
fn a_list_that_is_not_of_commits_is_filtered_as_it_is_typed() {
    let root = repository("git-filter");
    run(&root, "Ana", &["branch", "old"]);
    let app = press(open(&root), &[Action::OpenGit]);
    let mut app = press(app, &[Action::Move(Direction::Right); 2]);
    assert_eq!(app.tab, Tab::Branches);
    let names = |app: &App| -> Vec<String> {
        let rows = app.panel.iter().flat_map(|panel| &panel.rows);
        let marks = rows.flat_map(|row| &row.marks);
        marks.map(|mark| mark.text.clone()).collect()
    };
    let all = names(&app);
    assert_eq!(all.len(), 2);

    app = press(app, &[Action::StartSearch]);
    for letter in "OLD".chars() {
        app = press(app, &[Action::SearchInput(letter)]);
    }
    assert_eq!(names(&app), ["old"]);
    let app = press(app, &[Action::Enter]);
    assert_eq!(names(&app), ["old"]);
    // The first `Esc` shows all again; the dialog stays.
    let app = press(app, &[Action::Back]);
    assert_eq!(names(&app), all);
    assert!(press(app, &[Action::Back]).panel.is_none());
}

#[test]
fn a_stretch_of_the_review_is_marked_as_read() {
    let root = repository("git-stretch");
    let project = scan::scan(&root, 90, &Languages::default(), |_| {}).unwrap();
    let project = telescope_rs_core::model::Project {
        diff: Some(scan::diff::since(&project, "HEAD~1").unwrap()),
        ..project
    };
    let mut app = open(&root);
    app.project = Some(Arc::new(project));

    let mut app = press(app, &[Action::ShowDiff]);
    // Down to the row of the file, past what comes before it.
    // As many steps as there are rows: a row that is not there fails, and does not hang.
    let rows = app.panel.as_ref().map_or(0, |panel| panel.rows.len());
    let at_file = |app: &App| {
        app.panel.as_ref().is_some_and(|panel| {
            panel.rows[panel.selected]
                .text
                .ends_with("src/cart/cart.ts")
        })
    };
    for _ in 0..rows {
        if !at_file(&app) {
            app = press(app, &[DOWN]);
        }
    }
    assert!(at_file(&app), "{}", screen(&app));
    // What came and what went are both counted.
    assert_shows(&app, &["+2 −1"]);
    // Into the code beside the list, without another window.
    let app = press(app, &[Action::Enter]);
    assert!(app.commit.is_none() && app.peek().is_some());
    assert_shows(&app, &["const mine = 1;", "back to the list"]);

    // Elsewhere the space goes down a page.
    let space = KeyEvent::from(KeyCode::Char(' '));
    assert_eq!(keymap::action_for(&app, space), Some(Action::ToggleSeen));
    let (app, effects) = app::update(app, Action::ToggleSeen);
    assert!(matches!(effects[..], [Effect::SaveReviewed { .. }]));
    assert_shows(&app, &["✓ read"]);
    assert!(!screen(&app).contains("const mine = 1;"));
    let again = app::update(app.clone(), Action::ToggleSeen).0;
    assert_shows(&again, &["const mine = 1;"]);
    // Its only stretch: the whole file is read in the list below.
    assert_shows(&press(app, &[Action::Back]), &["✓      cart/cart.ts"]);
}
