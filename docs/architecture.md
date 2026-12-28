# Architecture

## Crates

```text
   crates/tui  ─────────►  crates/editor
        │                        │
        └────────►  crates/core  ◄┘
```

| Crate    | Knows                                              | Does not know                          |
| -------- | -------------------------------------------------- | -------------------------------------- |
| `core`   | Modules, folders, files, imports, symbols          | That screens, keys or editors exist    |
| `editor` | How to open a point in the editor, ask its cursor and its language server | What a module is; how things are shown |
| `tui`    | Focus, history, keys, drawing                      | How to find out any fact               |

The core asks a server that somebody else runs through `lsp::host::Host`, which the UI implements:
so the core still does not know editors ([ADR 0005](adr/0005-the-server-of-the-editor.md)).

`core::review` says what a change does to the project: it takes the changes that git tells and
builds the graph of the base to compare with. `review::changed` reads both sides of each file once,
`review::signals` gathers the alerts and `review::brief` reduces it all to one screen, which is what
the `Summary` tab and `tscope review` say.

Another UI depends on `core`, on `editor` if it wants to, and never on `tui`. The
example `crates/core/examples/dump.rs` is the smallest possible other UI: keep it
working, because it proves the separation.

### Where do I put this?

- Is it a fact about the project? `core::query`.
- Is it something the screen has to remember? `tui::state`, only data. Reading it: `tui::selection`
  and `tui::lines`. Changing it: `tui::app`.
- What is in a level, and what is it linked to? `core::query::levels`. Where does each thing go? `tui::axis`
  for a level, `tui::cards` for the contents of a file.
- What does a window say, and where is it? `tui::windows`.
- Is it a list that answers a question? The answer in `core::query`, the words in
  `tui::lists`, and `tui::panel` keeps the focus.
- Is it a name, a plural? `tui::names`. A color? `tui::theme`. Drawing? `tui::view`.
- Rows, pages and cuts with `…`? `tui`. The core always returns the whole list.

### No cycles

Files about different subjects do not depend on each other, not even through others. A module and
what is inside of it (`git.rs` and `git/log.rs`) may: they are one subject. The test
`files_do_not_depend_on_each_other` reads this repository with the program itself and fails with the
names of the files.

Inside the TUI, each row only knows those below it:

```text
 terminal
 app, view                    changes the state · draws it
 axis, windows, scroll, reader, keys, lists
 selection, lines, cards      read the state
 state                        what the screen shows, only data
 panel, ask, layout, action, names, files, canvas, theme
```

`view` may use `app`, never the opposite. When a type is needed below where it is, move the type down
instead of importing from above.

## From disk to screen

```text
 disk ──► scan::walk ─► scan::modules ─┐
          imports::extract (per file)  ├─► model::Project ─► query ─► UI
          imports::build_graph ─► layers┤     (immutable, Arc)
          scan::card (module) ─────────┤
 git ───► scan::churn, scan::diff ─────┘
 disk ──► source::read (one file) ─► UI   (on demand)
 LSP ───► lsp::outline / relations ─► Event ─► UI   (on demand)
```

The first scan hands over a **draft** as soon as the files and modules are known
(`Event::ProjectDraft`): the map opens with it, and the imports, the history and the descriptions
come with `Event::ProjectReady`, which has the same ids and leaves the user where they are.

`Project` is a snapshot: a new scan creates another one, with other ids. Whoever
keeps something across scans keeps the file path.

| Module of `core`  | Role                                                                    |
| ----------------- | ----------------------------------------------------------------------- |
| `scan::card`      | What a module says about itself, its main file and its public names     |
| `scan::churn`     | Commits per file, and pairs of files that change together               |
| `scan::diff`      | What the current branch changes                                         |
| `query::reach`    | Blast radius, path between files, links of a cycle                      |
| `query::reading`  | Where to start, loose files, hidden coupling, libraries                 |
| `query::nested`   | Which files are inside of the module of another one, and the cycles between files |
| `query::levels`   | The project as levels, one inside of the other: what is in each one, in layers, and its links |
| `query::structure`| The parts of a folder                                                   |
| `source`          | Text of a file, what each piece of it is and what it declares           |
| `syntax`          | Reads code: with a grammar, or by the patterns of a description (`syntax::plain`) |
| `languages`       | The [descriptions](languages.md) that the user added                    |
| `imports::added`  | Where the imports of a described language lead                          |
| `symbols`         | Symbols and their links from the text, without a server                 |
| `git`             | Commits, authors, branches, changes and old versions, asked to the `git` program |
| `rules`           | Reads `telescope-rs.toml` and finds the forbidden imports           |

| Module of `tui`   | Role                                                                    |
| ----------------- | ----------------------------------------------------------------------- |
| `app::level`      | Moving among the levels: beside the focus, along its links, in and out  |
| `app::navigate`   | Moving and entering on the screens of a file                            |
| `app::git`        | What to ask git, and what to do with the answers                        |
| `app::reader`     | Walking through the code dialog                                         |
| `app::mouse`      | What a click does. Places come from the functions that draw them        |
| `app::questions`  | The keys that answer with a list                                        |
| `state`           | What the screen shows, only data                                        |
| `ask`             | The questions for git and their answers                                 |
| `selection`       | What is in focus, whatever the screen, and the code to show for it      |
| `lines`           | What git says about the lines on the screen                             |
| `axis`            | Where everything goes on the screen of a level                          |
| `cards`           | Where the cards of the contents of a file go                            |
| `tiles`           | How the screen is divided among the stage and the windows: a tree       |
| `windows`         | The room of each tile, and what each window says                        |
| `scroll`          | How much of a tall drawing is in sight                                  |
| `popup`, `columns`, `bars` | Where the dialogs, the columns, and the first and last rows go |
| `reader`          | What the code dialog shows, and where                                   |
| `motion`          | Where each motion of Neovim leads in a text                             |
| `command`         | The commands after `:`                                                  |
| `lists`, `panel`  | The lists and their focus                                               |
| `report`          | What `--export mermaid` and `check` print                               |
| `trail`           | The marked files, in the settings folder of the user                    |
| `settings`        | The settings folder, and the choice of the theme                        |
| `theme`           | The colors by meaning, and their files (`theme::file`)                  |
| `app::themes`     | Trying and choosing a theme                                             |

A problem with something extra, such as a branch that does not exist, arrives as
`Event::Warning`: the project opens anyway.

## Threads

No async runtime ([ADR 0003](adr/0003-threads-without-async.md)).

- **UI**: waits for keys and events, calls `update` or `receive`, draws. It never
  reads the explored project, runs a process or waits for the LSP. Its only files are
  small and outside the explored project: the [trail](integrations.md#trail), read when the
  program opens and written when a file is marked, and the [themes](integrations.md#themes), read
  when it opens and when they are listed, with the choice written when it is made.
- **Source**: a short thread for each file shown in the structure window or the code dialog. An answer
  that arrives after the focus moved on is discarded.
- **Worker**, created by `Explorer::open`: receives `Request`, sends `Event`. The
  extraction of imports is shared by the cores with `std::thread::scope`.
- **LSP reader**, one per server.
- **Editor**: the calls run in a short thread created by the TUI, because `nvim`
  and `code` may take a while.

The TUI joins keys and events in a single `mpsc`, with one thread to read
`ratatui::crossterm::event::read`.

An LSP request that became stale (the user already moved to another symbol) may
still be answered: the UI stores the answer and only shows it if it is still the
current one.

## The TUI cycle

```text
 key ───► keymap::action_for ─► Action ─► app::update ──┐
 core event ───────────────────────────► app::receive ──┼─► (App, Vec<Effect>)
 text of a file ───────────────► app::receive_source ───┘         │
                                                 view::draw ◄─────┤
                                main loop runs the Effects ◄──────┘
```

`update`, `receive` and `receive_source` are pure: the test builds an `App`, applies
actions and compares. Drawing is tested with `ratatui::backend::TestBackend`.

## Size targets

A project with 10 thousand files should open within 3 seconds on a current
laptop, without LSP, and no key should take more than 50 ms to have an effect.
Measured on 2026-12-26, on 8 cores that were also busy with other work, three runs each:

| Project                                          | Files  | Size   | To open       | Slowest key |
| ------------------------------------------------ | ------ | ------ | ------------- | ----------- |
| Published crates, without files over 50 KB       | 11,007 | 80 MB  | 1.65 to 1.76 s | 4 ms        |
| Published crates, with large generated files     | 11,554 | 163 MB | 3.4 to 4.0 s  | 7 ms        |

So the target is met with files of ordinary size, and missed when much of the project is
generated code: most of the time is spent parsing. To measure:

```bash
cargo run --release -p telescope-rs-tui --example measure -- <folder>
```
