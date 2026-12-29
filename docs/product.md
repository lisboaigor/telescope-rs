# Product

The project was called `telescope-rs` until 2026-12-29: the owner chose `tscope`, the name of its
command, for everything. A settings folder and a rules file of the old name are still read.

## The destination

![What the destination looks like: the modules and who uses whom](assets/screens/map.png)

> I open a project I do not know, sometimes a huge one, and within minutes I know
> what the modules are, who depends on whom, where the heart is and what is inside
> the files that matter. When I find the place, it opens in my editor.

Every task is justified by that sentence.

## Decided by the project owner

These came from them, during the prototype. Do not reopen without asking.

- It is a graph with nodes and edges, **not** a sidebar file tree.
- There is **one screen for every level** of the project, from the areas down to the files, and it goes
  **from left to right**: who uses, what is beside the focus, what is used. Decided on 2026-12-28, over a
  prototype with a large project ([ADR 0009](adr/0009-one-screen-for-every-level.md)). It replaced four
  graphs drawn from top to bottom, which were confusing to move among. Since 2026-12-29 the
  screen starts as a graph of cards, and `f` changes to those three columns
  ([ADR 0010](adr/0010-the-graph-as-a-format.md)).
- The initial screen is the **review** when something changed, since 2026-12-28, and the **modules**
  view otherwise ([ADR 0007](adr/0007-the-review-comes-first.md)). The map is the context of the review.
- It is a **terminal** tool, in **Rust**, that connects to the editor in use.
- It uses **LSP** for the structure of the code: structs, classes, methods.
- The TUI is the primary UI, but **other UIs may appear**: the part that
  understands the project is decoupled from the UI.
- Only the links of the focus are drawn. A version with every file in a grid was rejected ("it's awful").
- In the content boxes, the **classification goes above the name** (`class` over
  `CartStore`), and for members it goes before it (`method addItem()`).
- A level shows **everything that is in it**, instead of hiding the rest in a `+N`. A discreet
  **separator** tells where each layer starts.
- Connected to an editor, **both use the same language server**, to save resources, where the editor
  allows it: Neovim does, VS Code does not without an extension.
- **First every feature of the explorer itself, then the editors.** The connection with
  Neovim and VS Code (`crates/editor`, `o`, `e`) is the last iteration of the
  [plan](plan.md).
- Every feature that was suggested by 2026-12-26 was **approved**.
- It looks like **futuristic software in a TUI, with windows and cards**. The
  prototype with this look was approved on 2026-12-26 and replaces the first one, of
  boxes inside fixed frames. What it means is in [screens](screens.md#look).
- **No shadows and no halos.** The approved prototype has them; the owner saw them in the
  product and did not like them.
- **No row of shortcuts** at the bottom of the screen: the keys are in a dialog, opened
  with `?`.
- A window shows the **structure of the file** in focus and, among the symbols of a file,
  the **code of the focused one**. It replaced a small preview of the
  code, which the dialog had made useless.
- The windows are **tiles**: they and the stage divide the screen, and nothing is over anything
  else.
- The code also opens **expanded, in the center**, to walk through it, like the details
  dialog of an object in an application.
- **What is beside a file matters more than its imports** to understand the structure: it is the first
  view of a file, and where the search and the lists lead.
- A folder is **a graph too, not a tree**: its subfolders and files are linked by the imports between them.
- The levels are rows of text; the contents of a file have cards. Cards have a **thin line and no fill**, so no color goes past the line. The selected one has the color
  of the selection and its name in bold. Windows and dialogs keep their borders.
- What does not fit can be **scrolled without moving the focus**.
- The imports of a file show **every neighbor**, in as many rows as it takes: the owner wants to
  see all the relations, so there is no `+N`.
- Inside of a folder, a Rust **`mod name;` is not an edge**: with it, almost every
  project looked full of cycles.
- The code is **walked through with the keys of Neovim**, and with its `:` commands, but only
  those that navigate.
- **Everything works with the mouse too**: a click on a row or a card chooses it and another one opens it; names,
  keys and tabs lead to their places at once. See [the list](screens.md#mouse).
- **`:q` quits**, as in Neovim, and `q` alone does not.
- The project is called **tscope** since 2026-12-27; before, project-explorer. The command is
  **`tscope`**, shorter to type.
- **No window floats or is dragged**: the owner tried docks and floating windows and dropped them for
  the tiles. Only what looks into the details of something may float, as the code dialog does.
  Dragging the line between two tiles resizes them.
- It is **integrated with git, with everything GitLens has that only reads**: authors, history of a
  file, line and symbol, people, graph, branches, stashes, comparison, search and old versions.
  What writes to the repository, needs an account or a network, or uses AI stays out. The one
  exception, asked for on 2026-12-27, is reading a pull request: with `--pr`, or choosing it in the
  git dialog, which reviews it in a copy and leaves the project as it is. Also asked for on
  2026-12-27: approving, commenting, refusing and merging it, each after a confirmation, and
  following the runs of the Actions.
- It helps to **review a change**, of a developer or written by an AI: what is not committed, what is
  new in the structure, in which order to read, what was already read and what has no test or is
  copied ([ADR 0006](adr/0006-reviewing-a-change.md)).
- It helps to **keep up with code written in volume**: only what changed since it was read, the
  riskiest first, who names what broke, lines no test ran, the trend by week, the rules in the CI
  and what an assistant co-wrote ([guide](reviewing-ai-code.md)).
- It has **themes, as in Neovim**: files that can be written and shared, with a list to try them.
- It opens a project in **any language**. Support for one is an **extension that the user adds**, so
  that the program is not born with languages a developer may not use ([languages](languages.md)).
- The last row has only the **keys that matter now**; all of them are in the dialog of `?`.
- The **code is one click away**: a click on the structure window opens it in the dialog.
- **The whole project is in English**, including what the screen shows and
  the prototype.

## Decided while building the skeleton

Choices made by whoever wrote these documents, not confirmed yet. Follow them,
but they are the first to change if the owner disagrees.

- Built-in languages: **Rust, TypeScript and JavaScript**. The prototype is TypeScript,
  and the owner's other projects are in Rust.
- Editors at first: **Neovim and VS Code**, both installed on the owner's machine.
  They have not said which one they use.
- The explorer starts its own LSP server ([ADR 0002](adr/0002-static-and-lsp.md)).
- The keys were unified across screens ([screens](screens.md#keys)), because in
  the prototype each screen was separate and some keys collided.
- In a terminal without 24-bit color, the look is simplified instead of approximated
  ([screens](screens.md#without-24-bit-color)).

## License

The program is under **MIT or Apache 2.0**, at the choice of who uses it, as is usual in Rust.
What is built into it may not ask for more than that: themes under the GNU GPL are kept apart, in
[`themes-gpl`](../themes-gpl/README.md).

## Systems

Linux, macOS and Windows, asked for by the owner on 2026-12-27. On Windows a Neovim that is already
open is not found: its servers are named pipes, which are not looked for yet.

## Out of scope for now

Editing, renaming or moving files; remote projects; a real second UI.

## Discarded, so they do not come back without a reason

- **AI summary of each module**: requires network and sending code outside. `--export` solves it
  better: the user chooses what to send and to whom.
- **Project quality score**: a single number does not help to understand anything.
- **All links at once**: becomes a tangle; it was the reason to show only those of the focused
  item.

## Frozen

Decided on 2026-12-28: the program is for reviewing changes, so what does not help with that gets no
new feature. It keeps working, and what is broken in it is fixed.

- Themes. An exception, asked for on 2026-12-29: they are chosen by group, then by theme.
- Authors and people (`A`).
- Trends (`tscope trend`).
- The git dialog, besides opening a pull request to review.
- Merging and the other actions on a pull request.

**On 2027-01-28**, what nobody used in the month before is removed. The program collects nothing, so
"used" is what the owner and [who measures](measuring.md) say they opened. Until then, a new
feature is only for the review, and only if the [measure](measuring.md) asks for it.
