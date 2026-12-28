# Implementation plan

Updated on 2026-12-27. Status: every iteration is written. The owner approved 9 and 10, the look
and the windows. 15, the editors, and 16, the review, wait for the owner to see them in their
terminal. 24 to 30, asked for on 2026-12-28, put [the review first](adr/0007-the-review-comes-first.md):
only 30 is still open, because it needs people.

## How to work

1. **One iteration at a time.** The next one only starts when the "done when" of
   the current one was seen working.
2. Each one ends in something you can run. "I created the types" does not count.
3. Ideas along the way go to the [parking lot](#parking-lot).
4. When finished: remove its `#[ignore]`s, update the status above and the state in
   `README.md` and `CLAUDE.md`.

**Definition of done**, for all of them: `fmt`, `clippy -D warnings` and tests
green; no `todo!` of the iteration left; tested on this repository, not only on
the small projects of the tests.

## Iterations

### 1. Read the project

`scan::walk`, `scan::modules`, `scan::scan` (with empty imports and layers),
`query::files_under`, `query::file_at`, `Explorer::open`.

**Done when** the `dump` example, run on this repository, shows the modules
`telescope-rs-core`, `telescope-rs-editor` and `telescope-rs-tui`.

### 2. Link the files

All of `imports` and `query::neighbors`.

**Done when** the iteration 2 tests in `crates/core/tests/scan.rs` pass.

### 3. Order the modules

`layers`, `scan::churn`, `query::module_links`, `query::folder_links`.

**Done when** the layer test passes, a new test covers a cycle, and the `dump` of a
real project shows layers that make sense to someone who knows it.

### 4. The first screen

`tui`: main loop, `keymap`, `app::update`, `app::receive`, `canvas`, `view::draw`,
`shell`, `map`, `module`.

**Done when** you can open a real project, walk around the map, enter a module and
come back; the terminal is normal after quitting, even after a `panic`; and
resizing does not break the screen. Show it to the owner before moving on.

### 5. Files

`view::folders`, a graph of what is in a folder (`query::structure`), `view::imports`, and going from file to file in `app::navigate`.

**Done when** you can go from a module to a file, walk through its neighbors, switch files,
folders and modules, and come back with `Esc`.

### 6. Inside the file

`lsp::transport`, `client`, `convert`, `start`, `outline`; `view::contents`.

**Done when** `s` on a Rust file shows its types and methods, and on a TypeScript
file, without the server installed, says what is missing.

### 7. Relations and search

`lsp::relations`, `view::columns`, `query::search`.

**Done when** you can follow who calls a method, from file to file, and come back
with `Esc`; and `/` finds modules, folders and files.

### 8. Large project

Measure the [targets](architecture.md#size-targets) on a large project and fix whatever
misses them.

**Done when** the measured numbers are written in `docs/architecture.md`.

### 9. The futuristic look

Approved by the owner on 2026-12-27.

It changes the map and the module screen, which were ready, and every screen after them:
[look](screens.md#look) and the overlay for the search and the keys.

**Done when** the map in a real terminal, side by side with the prototype, reads as the
same product, apart from what the owner [changed later](product.md#decided-by-the-project-owner);
and it is still readable with `COLORTERM` empty.

### 10. Windows and looking around

Approved by the owner on 2026-12-27.

Structure window, tiles, and the code dialog: [windows](screens.md#windows)
and [code dialog](screens.md#code-dialog).

**Done when** a window can be pushed to each side and resized with the keys, and no two tiles ever
overlap, at any size; the graph uses what the windows leave; the mouse is released on
quitting, even after a `panic`; and you can read a long file in the dialog, going from
symbol to symbol and finding a text; the graphs scroll without moving the focus; and the
imports of the most imported file show all of its neighbors. The zoom that came with this is gone since
iteration 31.

### 11. Where to look

[Lists](screens.md#lists) `i`, `x`, `m` and `y`: where to start, blast radius, path and why
there is a cycle. `query::reading_list`, `impact`, `path` and `cycle_links`.

**Done when**, on a project you know, the files in the list are the ones you would send a new
colleague to, and the path between two of them is a real chain of imports.

### 12. This branch

`--diff <branch>` and `d`: `scan::diff`, and the lit map.

**Done when** the list has the same files as `git diff --name-only <branch>...HEAD`, and a
branch that does not exist becomes a message, not a failure.

### 13. What stands out

What a module says about itself, hidden coupling (`u`), external libraries (`L`) and loose
files (`z`). `scan::card`, `query::hidden_coupling`, `libraries` and `loose_files`.

**Done when** a sample of each list, checked by hand on a real project, is right.

### 14. Beyond the screen

`--export json` and `--export mermaid`, `tscope check` and the trail (`b`, `B`).

**Done when** the diagram opens in a Mermaid viewer; `check` fails on a forbidden import and
passes without it; and a marked file is still there after closing and opening the program.

### Git, as in GitLens

Asked for by the owner after iteration 14, and not tied to a number: [git](screens.md#git).

**Done when** every view of [git](screens.md#git) answers on a real project, and the repository is
exactly as it was.

### Themes, as in Neovim

Asked for by the owner, and not tied to a number: [themes](screens.md#themes).

**Done when** the owner has seen the themes in their terminal, and one written by them shows up in
the list.

### Languages as extensions

Asked for by the owner, and not tied to a number: [languages](languages.md).

**Done when** a project in a language that nobody described opens, and one with a description shows
its modules, links and symbols, with or without a server.

### 15. Editors

The `editor` crate, the `o` and `e` keys and `app::follow`, which applies the place of the
editor cursor. Remove `unused_dependencies` from the root `Cargo.toml` and the last
`SKELETON` marks.

**Done when**, with Neovim open, `o` opens the central file in it and `e` brings the
explorer to the file where the cursor is.

Also asked by the owner: connected to Neovim, its language server is used instead of another
([ADR 0005](adr/0005-the-server-of-the-editor.md)).

### 16. Review a change

Asked for by the owner: `core::review`, `--diff` with what is not committed, `--pr`, the review list
and the files marked as seen ([ADR 0006](adr/0006-reviewing-a-change.md)).

**Done when** the owner reviews a real pull request with it and finds something that the diff of
GitHub would not show.

### 17. Read again only what changed

Asked for by the owner on 2026-12-27, with the six below, to keep up with the volume of code
written by AI ([why](reviewing-ai-code.md)). Marks by stretch of change.

**Done when** a commit on a branch already read brings back only its new stretches.

### 18. What needs reading, by risk

Generated, formatting and moved files folded away; the others by risk, with the reasons; the size
in sittings; clues in the new lines; the questions for the reviewer.

**Done when** on a real pull request the first files listed are the ones the owner would open
first.

### 19. Who names what changed

Public declarations removed, changed or new without use, with the files that name them. By name,
without a language server.

**Done when** a changed signature lists its callers on a real project.

### 20. Lines that no test ran

From an LCOV or Cobertura report.

**Done when** the report of a real project marks its new lines.

### 21. Trend by week

The `Trend` tab and `tscope trend`.

**Done when** 8 weeks of a real project are shown.

### 22. Rules in the CI

`check --base`, with annotations.

**Done when** a pull request with a new forbidden import fails in GitHub Actions.

### 23. What an assistant co-wrote

Told by `Co-authored-by`: in the lists, in the review and with `@ai` in the search.

**Done when** the commits of a real project written with an assistant are found.

### 24. Open on the review

`scan::diff::Against::Work`, which finds the base by itself, and the review open at the start.

**Done when** `tscope` on a branch with changes shows what to review, a folder without changes shows
the map, and a key pressed before the review is ready is not lost to it.

### 25. One screen

`core::review::brief` and the `Summary` tab: what may go wrong, what to read and what to skip, each
alert with its reason.

**Done when** the summary of a change of 20 files fits a terminal of 40 rows.

### 26. Alerts that are right

Tests compared one by one, handlers that drop errors, whole functions copied, calls left behind by a
signature, dependencies by name; nothing from generated files, texts and comments.

**Done when**, on changes that were not used to adjust them, at least three alerts in four are worth
the look.

### 27. C# that works well, as an extension

The table `[review]` of a description ([ADR 0008](adr/0008-languages-say-what-the-review-looks-for.md)).

**Done when** every alert of 26 works in C#, with a test, and a project of 17 thousand files still
opens in the time it did.

### 28. Without a screen

`tscope review`, as text, Markdown, annotations and JSON, and `--fail-on`.

**Done when** a pull request gets one comment that is updated, and an assistant can run it before
handing over.

### 29. Freeze

[What is frozen](product.md#frozen), and until when.

**Done when** the list has a date and `CLAUDE.md` points to it.

### 30. Measure

[How](measuring.md): ten real changes, then five other people.

**Done when** the owner and five people have filled in the table. An alert that is wrong in more than
one in four is fixed or removed.

### 31. One screen for every level

Chosen by the owner on 2026-12-28, over a prototype. `core::query::levels` and
[the screen of a level](screens.md#1-a-level-initial), in the place of the map, the module, the folder and the
import graph ([ADR 0009](adr/0009-one-screen-for-every-level.md)).

**Done when** the arrows mean the same at every level; following a link and going down keeps in sight where
it came from; the root of a project with almost 200 modules fits one screen; and each key takes less than
10 ms on it.

## Parking lot

Ideas and extensions **not approved**: do not build them unasked. What was refused is in
[product](product.md#discarded-so-they-do-not-come-back-without-a-reason).

- VS Code extension, to know the cursor.
- JetBrains.
- Update by itself when files change.
- Store the scan on disk.
- Storing the places of the windows across sessions.
- `extends` in `tsconfig.json`, and `tsconfig` files with other names.
- Dependencies renamed in `Cargo.toml` (`package = "…"`).
