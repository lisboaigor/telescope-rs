//! The main loop: the only part that touches the terminal and the core's threads.

use std::io;
use std::panic;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, KeyEvent, MouseEvent,
};
use ratatui::crossterm::execute;
use telescope_rs_core::explorer::{Event, Explorer, Options};
use telescope_rs_core::languages;
use telescope_rs_core::lsp::host::Host;
use telescope_rs_core::model::Location;
use telescope_rs_core::paths;
use telescope_rs_core::review::act::{self, Act, ActError, Standing};
use telescope_rs_core::review::{copy, pull};
use telescope_rs_core::scan::diff::Against;
use telescope_rs_core::source::{self, Source};
use telescope_rs_editor::{Editor, detect};

use crate::app::{self, CHOOSE_IT, editor, git, themes};
use crate::reviewed::{self, Reviewed};
use crate::state::{App, Effect, Opening};
use crate::theme::{self, file};
use crate::trail::{self, Trails};
use crate::{Cli, RunError, ask, keymap, view};
use crate::{host, settings};

/// Everything the loop waits for, in a single channel.
enum Message {
    Key(KeyEvent),
    Mouse(MouseEvent),
    /// Resize or focus: only draw again.
    Redraw,
    /// From the explorer of this generation.
    Core(u32, Event),
    /// The copy with a pull request is ready, or could not be made.
    Pull(u64, Result<PathBuf, String>),
    /// Time to look again at the Actions.
    Follow(u64),
    /// How a pull request stands.
    Standing(Result<Standing, String>),
    /// What was sent to a pull request, and how it went.
    Acted(Act, Result<(), String>),
    Source(PathBuf, Result<Source, String>),
    Declarations(String, Vec<Location>),
    Git(ask::Answer),
    Opened(Result<PathBuf, String>),
    Cursor(Result<Option<Location>, String>),
    /// A Neovim on the project appeared, or the one in use went away.
    Editor(Option<PathBuf>),
    InputFailed(io::Error),
    CoreStopped(u32),
}

/// How long between two looks at the Actions.
const FOLLOW: Duration = Duration::from_secs(10);

/// Opens the project and the screen, and restores the terminal at the end.
pub(crate) fn run(cli: &Cli) -> Result<(), RunError> {
    let settings = settings::folder();
    let app = with_format(with_theme(cli, settings.as_deref())?, settings.as_deref());
    // It also installs the hook that restores the terminal on `panic`.
    let mut terminal = ratatui::try_init()?;
    let restore = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        restore(info);
    }));
    let result = execute!(io::stdout(), EnableMouseCapture)
        .map_err(RunError::from)
        .and_then(|()| main_loop(&mut terminal, cli, app));
    // Both must be tried, even if the first one fails.
    let released = execute!(io::stdout(), DisableMouseCapture);
    ratatui::try_restore()?;
    released?;
    result
}

/// Checks the pull request out in the copy of the project.
fn copy_of(project: &Path, number: u64) -> Result<PathBuf, String> {
    let cache = settings::cache().ok_or("neither XDG_CACHE_HOME nor HOME is set")?;
    let base = pull::base(project, number).map_err(|error| error.to_string())?;
    let cache = cache.join("pulls");
    copy::checkout(project, number, &base, &cache).map_err(|error| error.to_string())
}

/// How often a Neovim is looked for, while there is none.
const LOOK: Duration = Duration::from_secs(3);

/// Tells the loop, and the host, when a Neovim on the project appears or goes away.
fn look_for_neovim(root: &Path, neovim: &host::Address, sender: &Sender<Message>) {
    let Ok(root) = paths::canonical(root) else {
        return;
    };
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    loop {
        let current = neovim.get();
        if !current.as_ref().is_some_and(|address| address.exists()) {
            let found = telescope_rs_editor::neovim::find(&folder, &root);
            if found != current {
                neovim.set(found.clone());
                if sender.send(Message::Editor(found)).is_err() {
                    return;
                }
            }
        }
        thread::sleep(LOOK);
    }
}

/// The same place, by the path of the file without links, as the project has it.
fn real_path(mut location: Location) -> Location {
    if let Ok(path) = paths::canonical(&location.path) {
        location.path = path;
    }
    location
}

/// Whether the terminal says it has 24-bit color.
fn has_true_color() -> bool {
    std::env::var("COLORTERM").is_ok_and(|value| value == "truecolor" || value == "24bit")
}

/// Opens an address in the browser of the user. Without one, the address stays on the last row.
fn open_link(address: &str) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let opened = Command::new(program)
        .arg(address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    // Its messages would go over the drawing.
    drop(opened);
}

/// Seconds since 1970.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0))
}

/// The screen with the theme asked for in the command or, without one, with what the user keeps.
/// Only the first is worth not opening: what is wrong with the other becomes a notice.
fn with_theme(cli: &Cli, settings: Option<&Path>) -> Result<App, RunError> {
    let folder = settings.map(|settings| settings.join(file::FOLDER));
    if let Some(name) = &cli.theme {
        return Ok(themes::start(App::default(), folder.as_deref(), name)?);
    }
    let app = App {
        theme_name: theme::DEFAULT.into(),
        ..App::default()
    };
    let kept = settings.map_or(Ok(None), |settings| {
        settings::theme(&settings.join(settings::FILE))
    });
    let started = match kept {
        Ok(None) => return Ok(app),
        Ok(Some(name)) => {
            themes::start(app.clone(), folder.as_deref(), &name).map_err(|error| error.to_string())
        }
        Err(error) => Err(error.to_string()),
    };
    Ok(started.unwrap_or_else(|notice| App {
        notice: Some(notice),
        ..app
    }))
}

/// The screen with the format the user keeps. What is wrong with it becomes a notice.
fn with_format(app: App, settings: Option<&Path>) -> App {
    let kept = settings.map_or(Ok(true), |settings| {
        settings::graph(&settings.join(settings::FILE))
    });
    match kept {
        Ok(graph) => App { graph, ..app },
        // The theme may have said it already: the file is the same.
        Err(error) => App {
            graph: true,
            notice: app.notice.or_else(|| Some(error.to_string())),
            ..app
        },
    }
}

fn main_loop(terminal: &mut DefaultTerminal, cli: &Cli, app: App) -> Result<(), RunError> {
    let (languages, invalid) = settings::languages()
        .map(|folder| languages::load(&folder))
        .unwrap_or_default();
    let found = cli.nvim.clone().map(|address| Editor::Neovim { address });
    let found = found.or_else(|| detect::detect(|name| std::env::var(name).ok()));
    // Its language server serves the explorer too.
    let neovim = host::Address::default();
    if let Some(Editor::Neovim { address }) = &found {
        neovim.set(Some(address.clone()));
    }
    // Without anything that says which editor, a Neovim on this project is looked for.
    let is_looking = found.is_none();
    let has_host = !matches!(found, Some(Editor::VsCode));
    let (sender, messages) = mpsc::channel();
    let keys = sender.clone();
    thread::spawn(move || read_keys(&keys));
    // Which explorer the events are of: those of one that was left behind are ignored.
    let mut generation = 0;
    let open = |root: PathBuf, base: Option<Against>, generation: u32| {
        let options = Options {
            root,
            churn_days: cli.churn_days,
            languages: languages.clone(),
            base,
        };
        let host: Option<Box<dyn Host>> =
            has_host.then(|| Box::new(neovim.clone()) as Box<dyn Host>);
        let (explorer, events) = Explorer::open_with(options, host);
        let core = sender.clone();
        thread::spawn(move || forward_events(&events, &core, generation));
        explorer
    };
    // Without being asked for something else, what is being worked on.
    let own = cli.against().unwrap_or(Against::Work);
    let mut explorer = open(cli.path.clone(), Some(own.clone()), generation);
    if is_looking {
        let (root, neovim, sender) = (cli.path.clone(), neovim.clone(), sender.clone());
        thread::spawn(move || look_for_neovim(&root, &neovim, &sender));
    }

    let trail_file = trail::default_file();
    let trails = trail_file.as_deref().map_or(Ok(Trails::new()), trail::load);
    let seen_file = reviewed::default_file();
    let seen = seen_file
        .as_deref()
        .map_or(Ok(Reviewed::new()), reviewed::load);
    let mut app = App {
        editor: found,
        notice: trails
            .as_ref()
            .err()
            .map(|error| format!("the trail could not be read: {error}"))
            .or_else(|| {
                let error = seen.as_ref().err()?;
                Some(format!("what was reviewed could not be read: {error}"))
            })
            .or(app.notice)
            .or_else(|| {
                let error = invalid.first()?.to_string();
                // Only the first line: the rest shows where in the file.
                error.lines().next().map(str::to_owned)
            }),
        trails: trails.unwrap_or_default(),
        reviewed: seen.unwrap_or_default(),
        churn_days: cli.churn_days,
        few_colors: !has_true_color(),
        wants_review: true,
        ..app
    };
    loop {
        app = app::resized(app, terminal.size()?);
        app.now = now();
        terminal.draw(|frame| view::draw(frame, &app))?;

        // Wait for one message and take the others that are already there: a burst of
        // events becomes a single drawing.
        let Ok(first) = messages.recv() else {
            return Ok(());
        };
        for message in std::iter::once(first).chain(messages.try_iter()) {
            let (next, effects) = match message {
                Message::Key(key) => match keymap::action_for(&app, key) {
                    Some(action) => app::update(app, action),
                    None => continue,
                },
                Message::Mouse(event) => match keymap::action_for_mouse(event) {
                    Some(action) => app::update(app, action),
                    None => continue,
                },
                Message::Core(of, event) if of == generation => app::receive(app, event),
                Message::Core(..) => continue,
                Message::Pull(number, Ok(root)) => {
                    generation += 1;
                    explorer = open(root, Some(Against::Pull(Some(number))), generation);
                    app = app::moved(app, true);
                    continue;
                }
                Message::Pull(_, Err(message)) => {
                    app.notice = Some(message);
                    continue;
                }
                Message::Source(path, source) => {
                    app = app::receive_source(app, path, source);
                    continue;
                }
                Message::Declarations(name, found) => app::receive_declarations(app, &name, &found),
                Message::Git(answer) => git::receive(app, answer),
                Message::Opened(result) => {
                    app = editor::opened(app, result);
                    continue;
                }
                Message::Cursor(place) => editor::follow(app, place),
                Message::Editor(address) => {
                    app.editor = address.map(|address| Editor::Neovim { address });
                    continue;
                }
                Message::Redraw => continue,
                Message::Follow(chain) => app::git::follow(app, chain),
                Message::Standing(answer) => (app::pull::standing(app, answer), Vec::new()),
                Message::Acted(act, answer) => (app::pull::sent(app, &act, answer), Vec::new()),
                Message::InputFailed(error) => return Err(error.into()),
                Message::CoreStopped(of) if of == generation => return Err(RunError::CoreStopped),
                Message::CoreStopped(_) => continue,
            };
            app = next;
            for effect in effects {
                match effect {
                    Effect::Quit => return Ok(()),
                    Effect::ReadSource(path) => {
                        let Some(project) = app.project.clone() else {
                            continue;
                        };
                        let sender = sender.clone();
                        thread::spawn(move || {
                            let source = source::read(&project.languages, &path)
                                .map_err(|error| error.to_string());
                            let _ = sender.send(Message::Source(path, source));
                        });
                    }
                    Effect::FindDeclaration { name, paths } => {
                        let Some(project) = app.project.clone() else {
                            continue;
                        };
                        let sender = sender.clone();
                        thread::spawn(move || {
                            let found = source::declarations(&project.languages, &paths, &name);
                            let _ = sender.send(Message::Declarations(name, found));
                        });
                    }
                    Effect::OpenLink(address) => {
                        thread::spawn(move || open_link(&address));
                    }
                    Effect::AskGit(request) => {
                        let Some(project) = app.project.clone() else {
                            continue;
                        };
                        let sender = sender.clone();
                        thread::spawn(move || {
                            let answer = ask::ask(&project.root, &project.languages, request);
                            let _ = sender.send(Message::Git(answer));
                        });
                    }
                    Effect::SaveTrail { root, marks } => {
                        let saved = trail_file
                            .as_ref()
                            .map_or(Ok(()), |file| trail::save(file, &root, &marks));
                        if let Err(error) = saved {
                            app.notice = Some(format!("the trail was not saved: {error}"));
                        }
                    }
                    Effect::SaveReviewed { root, seen } => {
                        let saved = seen_file
                            .as_ref()
                            .map_or(Ok(()), |file| reviewed::save(file, &root, &seen));
                        if let Err(error) = saved {
                            app.notice = Some(format!("what was reviewed was not saved: {error}"));
                        }
                    }
                    Effect::Follow(chain) => {
                        let sender = sender.clone();
                        thread::spawn(move || {
                            thread::sleep(FOLLOW);
                            let _ = sender.send(Message::Follow(chain));
                        });
                    }
                    // Both ask GitHub, which takes a while.
                    Effect::PullStanding(url) => {
                        let Some(project) = app.project.clone() else {
                            continue;
                        };
                        let sender = sender.clone();
                        thread::spawn(move || {
                            let answer = act::standing(&project.root, &url)
                                .map_err(|error| error.to_string());
                            let _ = sender.send(Message::Standing(answer));
                        });
                    }
                    Effect::ActOnPull { url, head, act } => {
                        let Some(project) = app.project.clone() else {
                            continue;
                        };
                        let sender = sender.clone();
                        thread::spawn(move || {
                            let answer =
                                act::act(&project.root, &url, &head, &act).map_err(|error| {
                                    match error {
                                        ActError::NotRead => format!("{error}: {CHOOSE_IT}"),
                                        _ => error.to_string(),
                                    }
                                });
                            let _ = sender.send(Message::Acted(act, answer));
                        });
                    }
                    Effect::Open(Opening::Home) => {
                        generation += 1;
                        explorer = open(cli.path.clone(), Some(own.clone()), generation);
                        app = app::moved(app, false);
                    }
                    Effect::Open(Opening::Pull(number)) => {
                        let (project, sender) = (cli.path.clone(), sender.clone());
                        thread::spawn(move || {
                            let copy = copy_of(&project, number);
                            let _ = sender.send(Message::Pull(number, copy));
                        });
                    }
                    // A few small files of the user, read when asked for.
                    Effect::ReadThemes => {
                        let folder = settings::folder().map(|folder| folder.join(file::FOLDER));
                        app = themes::receive(app, file::list(folder.as_deref()));
                    }
                    Effect::SaveTheme(name) => {
                        let saved = settings::folder().map_or(Ok(()), |folder| {
                            settings::save_theme(&folder.join(settings::FILE), &name)
                        });
                        if let Err(error) = saved {
                            app.notice = Some(format!("the theme was not saved: {error}"));
                        }
                    }
                    Effect::SaveGraph(graph) => {
                        let saved = settings::folder().map_or(Ok(()), |folder| {
                            settings::save_graph(&folder.join(settings::FILE), graph)
                        });
                        if let Err(error) = saved {
                            app.notice = Some(format!("the format was not saved: {error}"));
                        }
                    }
                    Effect::Rescan => explorer.rescan(),
                    Effect::RequestOutline(file) => explorer.request_outline(file),
                    Effect::RequestRelations(symbol) => explorer.request_relations(symbol),
                    // Both programs may take a while.
                    Effect::OpenInEditor(location) => {
                        let Some(found) = app.editor.clone() else {
                            continue;
                        };
                        let sender = sender.clone();
                        thread::spawn(move || {
                            let opened = telescope_rs_editor::open(&found, &location)
                                .map(|()| location.path)
                                .map_err(|error| error.to_string());
                            let _ = sender.send(Message::Opened(opened));
                        });
                    }
                    Effect::AskCursor => {
                        let Some(found) = app.editor.clone() else {
                            continue;
                        };
                        let sender = sender.clone();
                        thread::spawn(move || {
                            let place = telescope_rs_editor::cursor(&found)
                                .map(|place| place.map(real_path))
                                .map_err(|error| error.to_string());
                            let _ = sender.send(Message::Cursor(place));
                        });
                    }
                }
            }
        }
    }
}

/// Runs until the loop is gone. While waiting for a key it cannot be stopped, but the
/// end of the program takes it along.
fn read_keys(sender: &Sender<Message>) {
    loop {
        let message = match event::read() {
            Ok(event::Event::Key(key)) => Message::Key(key),
            // The pointer moving around, or another button.
            Ok(event::Event::Mouse(mouse)) if keymap::action_for_mouse(mouse).is_none() => continue,
            Ok(event::Event::Mouse(mouse)) => Message::Mouse(mouse),
            Ok(_) => Message::Redraw,
            Err(error) => {
                let _ = sender.send(Message::InputFailed(error));
                return;
            }
        };
        if sender.send(message).is_err() {
            return;
        }
    }
}

fn forward_events(events: &Receiver<Event>, sender: &Sender<Message>, generation: u32) {
    for event in events {
        if sender.send(Message::Core(generation, event)).is_err() {
            return;
        }
    }
    let _ = sender.send(Message::CoreStopped(generation));
}
