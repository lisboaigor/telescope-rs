# Screens

Each screen has a reference in [`prototype/screens/`](prototype/screens), 150
columns by 42 rows. **Copy the composition and the meaning, not the fixed
positions**: the real TUI adapts to the terminal. The references are in Portuguese;
the product is in English, with the labels given here. Later decisions of the owner
changed what the references show: the only light around things is their own border, there
is no row of shortcuts, and the windows are tiles that never cover the graph. Where they differ, this document wins.

## Look

Futuristic software, made only of characters and colors: neon over deep space, and
planes one above the other. There are four, from the deepest to the highest:

1. **Space**: almost black blue, slightly lighter towards the bottom, with a faint grid
   of dots.
2. **Graph**: lines and cards. It has no frame, only lit corners (`┏━━`) and its title.
3. **Windows**: details, code, activity and, on the screens of a file, the list of the
   folder.
4. **Overlay**: the search, the lists, the code dialog and the keys. The screen behind it
   darkens.

Windows have **their own surface**, lighter than space, and are beside the graph, never over it.
Only the overlay floats. Nothing is drawn around them.

A **card** is a thin rounded line (`╭─╮`) and text, **without a fill**. The line runs through
the middle of its cells, and a cell has a single background: a fill would either go past the
line or stop short of it. The lines of the graph join it with `┴` and `┬`. The **focused** one
has its line and its name in the color of the selection, the name in bold. Zoomed out, a card
is a single row: there is no room for a line, and it is a solid surface. Windows and dialogs have a border, heavy (`┏━┓`) on
the chosen window and on what opens over the screen.

A card linked to the focused one takes the color of the link in its line and its caption.
The border of a window goes from cyan to violet, from left to right. Lines go under the
cards. Colors come from the [theme](#themes); where they differ from the prototype, the theme wins.
The ones named in this document are those of `neon`, the default.

### Without 24-bit color

Gradients need 24-bit color. If `COLORTERM` is neither `truecolor` nor
`24bit`, use the 256 colors without them: solid surfaces, single-color borders and the
color of the selection on the focus. Everything must still be readable, because meaning is never
only in the color.

## Common frame

![The common frame: the path on top, the stage, the windows and the keys below](assets/screens/map.png)

- **First row**: `telescope-rs`, the current path, counts, connected editor.
- **Stage**: the current screen. It is a tile, and the one that gets what the others leave.
- **Windows**: the other tiles.
- **Last row**: the mode, the few keys that matter now (or the answer to the last key)
  and, on the right, `? all keys`. The modes are `NORMAL`, `SEARCH`, `LIST`, `CODE` and
  `WINDOW`, also `COMMIT` and `THEMES`.

Below 100 × 30, only a notice with the current and the required size.

### Windows

| Key | Window   | What it shows                                             | Starts       |
| --- | -------- | --------------------------------------------------------- | ------------ |
| `1` | Details  | The focused module, folder, file or symbol, and its links | On the right |
| `2` | Activity | The last 6 messages of the language server                | On the right |
| `3` | Folder   | The files of the folder. Only on the screens of a file    | On the left, closed on the folders view |
| `4` | Structure | What the file in focus declares, with the line of each   | On the right |

- Title on the border, on the left; its number, on the right.
- The number shows or hides it. Below 130 columns, the ones that start on the right start
  hidden.
- On the folders view, window `3` starts closed, because the graph already has the same
  names. `3` opens it.
- `0` puts them all back: places, sizes and which ones are open.
- All this belongs to the session: it is not stored, and survives switching screens.

**Structure window.** What the file declares, in groups with their counts: types, functions,
constants and modules. What belongs to a type goes below it: its methods and, in Rust, those
of each trait it implements, below the name of the trait. A letter tells the kinds apart
(`S` struct, `C` class, `E` enum, `T` trait, `I` interface, `=` alias, `ƒ` function, `#`
constant), what the others can use is brighter, and the line is on the right. Fields and
variants are left out: the contents screen has them. It comes from static analysis, so it
needs no language server. Without one, the contents and the links of a symbol also come from the
text, and the links are called `≈ Named at` ([languages](languages.md)). A module shows its main file (`lib.rs`, `index.ts`).

On a **folder**, and on a module without a main file, it shows what is inside: all the
subfolders, each below the one it is in, with how many files they have, and the files
directly there, with `▲` who imports them and `▼` what they import. A click on one goes to it.

On the contents and on the columns of a symbol, which already show the structure, the window
has the **code of the symbol** in focus instead, with a bar beside its lines. It starts at the
comments above the symbol if they are short, and at the symbol if they are not.

The wheel scrolls it, until the focus changes, and a click opens the
[code dialog](#code-dialog) on that line.

**Tiles.** The graph and the windows divide the screen: nothing is over anything else, and
what one leaves the others take. There is an empty row or column between two of them. At the
start the folder is on the left, the graph in the middle, and the details, the structure and the
activity are on the right, one below the other. The structure and the folder fill their column;
the details and the activity take what their content needs. The windows give way to the graph
until it has 60 columns by 23 rows, down to 25 columns by 5 rows each. If not even that fits,
the graph shrinks, down to 44 by 16. With less than that a window does not open, or, if the user
asked for it, another one gives its place and a notice says which. In a wide window, the lists
of the details go side by side.

**Only what looks into something floats**, over a darkened screen, and it closes with `Esc`: the
code, a commit, the lists, the search, the themes and the keys. Nothing is dragged.

**With the keys.** `w` chooses a window, `w` again the next one, and after the last one the graph.
The chosen tile has a heavy border. While the mode is `WINDOW`, the keys below act on it, and the
others do not reach the graph.

| Key                             | Action                                             |
| ------------------------------- | -------------------------------------------------- |
| Arrows, `h j k l`               | Choose the tile that is there                      |
| `Shift`+arrows, `H` `J` `K` `L` | Push it there                                      |
| `s`                             | Put it and the next one side by side, or one below the other. Again, back |
| `<` `>`                         | Narrower and wider, by 4 columns                   |
| `-` `+`                         | Shorter and taller, by 1 row                       |
| `Enter`, `Esc`                  | Finish                                             |

A push is one step. Among tiles in the same direction, it trades places with the next one; to the
side of a window, it goes below it, and pushed again, past it. Where there is nothing next, it
leaves the ones it was with and takes the whole side. The graph is pushed like the others. A
hidden window keeps its place and comes back to it.

## Drawing rules

- Always from top to bottom: `▲` who uses, `▼` what is used.
- Only the links of the **focused item** appear. Drawing them all becomes noise.
- No line runs over a name.
- A card is **as wide as its name**, between a narrowest and a widest width. A longer name takes
  more lines, broken after `_`, `-`, `.`, `/` or before a capital letter, up to 2 lines (3 up close);
  what still does not fit ends in `…`. The cards of a row are as tall as the tallest, so that no line
  runs over a name.
- All the rows of a graph share the same columns of cards, each card in the middle of its column. Within a layer, those that are linked
  are close: the order comes from the links of the whole graph, computed once. Places depend
  neither on the focus nor on its links, so nothing moves when the focus does.
- The line says how strong a link is, next to the strongest one of the focus: thick (`━`) from half
  of it on, dotted (`┄`) up to a tenth of it, and thin otherwise. With few imports in all of them
  every line is thin. Where links share a stretch, the strongest one shows.
- One step further than the links there are no lines, only a weaker color and `▲▲ indirect` (who
  uses the users of the focus) or `▼▼ indirect` (what is used by what it uses).
- From the focus leaves one trunk up, to who uses it, and one down, to what it uses, in the
  closest free column between cards, with a branch along each row. As every line is of the
  focus, one empty row between two rows of cards is enough for all of them. A cell has a
  single color, so a stretch shared by links of different kinds is neutral, and each link has
  its color from where it leaves. Layers are one
  row farther apart than the rows of the same layer. With room to spare, both are looser.
- Arrows leave from the focused card. On the import graph, they always leave from the file in
  the center.
- Whoever draws asks the theme for a color by its meaning. In `neon`: cyan is focus; magenta comes in; yellow
  goes out; red is a cycle. The meaning also appears in `▲ ▼ ⇄`, never only in the
  color.
- On the details window, each link has a bar relative to the largest one of its list.
- An empty list says it is empty (`none`).
- A name that does not fit ends in `…`; a path that does not fit **starts** with `…`.
- Text width is measured in cells (`ratatui::text::Span::width`), not in bytes.

## When it does not fit

Only if a graph is taller than the stage, in this order, and never because of the focus:

1. **Layers share a row.** Those in the middle that fit side by side do, with `›` between them, from
   the one above to the one below. The label says which ones: `2–4/7`.
2. **Alike boxes become one.** Four or more of the same layer with the same users and the same uses,
   or that have a single import from or to the open module, are a box such as `12 modules`. `Enter`
   opens it in its place and `Esc` closes it; the details window lists what is in it. Going to
   something that is in a group, by the search for instance, opens the group.
3. It scrolls.

The import graph never groups: it shows every neighbor.

## Looking around

![The module map up close, with more on each card](assets/screens/zoom.png)

A drawing taller than the stage scrolls, with `↑ more` and `↓ more` in the corners. The focus
is always in sight and, on the graphs, the part that shows the most of its links is chosen,
with something above and something below whenever there is and it fits. It never starts in the
middle of a card. On the graphs (map, module, folders and imports) and on the
contents you can also **look around without moving the focus**: the wheel, `Shift`+`↑ ↓` or
`J` `K`, `PageUp` and `PageDown`, and `Home` and `End`. Moving the focus brings it back
into sight. Where there is nothing to scroll, the wheel walks through the list.

**Zoom**, only on the graphs: `+` and `-`, or `Ctrl` and the wheel.

| Level  | Card                                                                             |
| ------ | -------------------------------------------------------------------------------- |
| Far    | One row: the name, with `▲`, `▼` or `⇄` if it is linked. The most relations at once |
| Normal | Name and one fact. The one it starts with                                        |
| Near   | Also how many files it has or, for a file, `▲ N ▼ N`, and the changes            |

## The screens

### 1. Module map (initial)

![The module map in layers](assets/screens/map.png)

![The heat map: changes of each module](assets/screens/heat.png)

[`01-map.txt`](prototype/screens/01-map.txt), [`02-heat-map.txt`](prototype/screens/02-heat-map.txt)

- One band of boxes per layer of `Layering`. The prototype has four, with made-up
  names. In the product, the top layer is called `Entries`, the bottom one `Base`,
  and the ones in between are `2 of 7`. The explored project may
  [name them](integrations.md#rules). Rows of the same layer have no mark between them.
- Box: name and, below it, `N files`. If it is linked to the focused module, the
  caption becomes `▲ used N`, `▼ uses N` or `⇄ cycle N`. A module in a cycle carries
  `⇄` in its name.
- A Rust module and what is inside of it (`git.rs` and `git/log.rs`) use each other all the time and are
  one subject: that is not a cycle, and the caption is `▼ N  ▲ N`. It is one if the way back goes through
  something outside of the module.
- The project name in front of a module name is left out: in the project `shop`,
  `shop-core` is `core`. The details window has the full name.
- A layer that does not fit the width takes as many rows as it needs: the map never
  hides a module. More rows than fit the height: scrolls, keeping the focus in sight.
- `↑ ↓` goes to the row above or below, to the horizontally closest box. `← →` walks
  through the whole layer, and the others that share its row, wrapping around.
- Heat (`c`): the color of the line and of the caption shows the changes in the window, relative to the most
  active module, and the caption becomes `N changes`. A change is a commit touching a
  file: a commit that touches 5 files counts 5, so it is not called a commit.
- Starts at the module with the most links.
- **Lit map**: after `x` or `d`, the modules reached or changed are lit, with `◉ N files`,
  and the title says why. After `d`, those that the changes reach say `○ reaches N`. `Esc` turns the lights off.
- The details of a module start with what it says about itself: the description in its
  manifest, or else the first paragraph of its `README.md`, or of the `//!` of its main
  file. Then come the public names of the main file, after `offers`.

### 2. Module

![Inside a module: who uses it, its folders, what it uses](assets/screens/module.png)

[`04-module.txt`](prototype/screens/04-module.txt)

Three bands: who uses the module, the folders inside it, what it uses. A module that
is on both sides (cycle) appears only on top. Folders that only lead to another one,
such as a lonely `src`, are skipped, and files outside any subfolder get a box with the
name of the folder they are in. `Enter` on a folder opens it on the
folders view; on a neighbor, it opens that module.

### 3. File: three views of the same file

![Folders: the graph of the open folder](assets/screens/folders.png)

![Imports: who imports the file and what it imports](assets/screens/imports.png)

![Contents: the types of the file and their members](assets/screens/contents.png)

![A long name takes two lines of its card](assets/screens/python.png)

The tabs `t folders`, `g imports`, `s contents` are on the first row of the stage.
Switching tabs keeps the file. The tabs replace each other, so `Esc` leaves the file
instead of walking back through them. The folders come first: a folder of the module
screen, a search result and a row of a list all open that view. Window `3` lists the folder
on the other two.

**Folders (`t`)**: [`07-folders.txt`](prototype/screens/07-folders.txt) shows a tree, which the
owner replaced by a graph.

- Each subfolder and each file of the open folder is a node, and the imports between them
  are the edges, drawn as on the map: layers from top to bottom, and only the edges of the
  focus. A subfolder stands for everything below it. Imports to or from outside the folder
  are not edges: beside the tabs, `outside ▲ 7 ▼ 4` counts those of the focus, and `g` shows them.
- The file of the module of the folder, as `scan.rs` beside `scan/`, is also a node when it imports
  something of the folder, or the folder imports it. Without it, files that only that one brings
  together would look unrelated.
- The first card, `Folder`, is the open folder itself. Then come the layers, from `Entries`
  to `Base`, and at the end, under `Apart`, what has no link to the others.
- In Rust, a `mod name;` is not an edge here: it only says where a file is, which the
  folder already shows. It still counts everywhere else.
- The caption of a file is `▲ N ▼ N`: how many files of the whole project import it and how
  many it imports. That of a folder is how many files it has. If it is linked to the focus,
  the caption says how, as on the map.
- It opens with the focus on the file it was asked for or, for a folder, on the part with
  the most links.
- `Enter` on a subfolder goes into it, and on a file shows its contents. On the first card
  it goes up: to the parent folder or, from the top one, to the module.

**Imports (`g`)**: [`05-imports.txt`](prototype/screens/05-imports.txt), [`06-imports-overflow.txt`](prototype/screens/06-imports-overflow.txt)

- The file in the center, **every** file that imports it above, everything it imports below,
  in as many rows as it takes. It is the drawing of the map, with the same scroll and zoom.
- A file on both sides appears only above, in the color of a cycle and with `⇄`, unless one is inside of
  the module of the other.
- `Enter` on the file in the center shows its contents.
- `Enter` on a neighbor puts it in the center, still on this view. `Esc` undoes it.
- Caption of the card: `same folder`, the folder (if in the same module) or
  `module/folder`.

**Contents (`s`)**: [`08-contents.txt`](prototype/screens/08-contents.txt)

- One card per top-level symbol: classification above, name below. The members go down
  with the classification before the name.
- Labels for members: `field`, `method`, `variant`; for the top level, the word of the
  language (`class`, `struct`, `trait`, `function`).
- In Rust, the `impl X` blocks join the card of `X`. `impl Trait for X` appears as a member
  `impl Trait`, with the methods below it.
- Each card is as wide as its own longest text, within limits, and two always fit side by side. A
  long name of a type or function takes two lines.
- `← →` switches cards, `↑ ↓` walks through the symbols, `Enter` shows the links of the
  symbol, like `r`.
- The details window shows the links of the focused symbol.
- Without LSP: says which program is missing, and `R` tries again. While indexing: the
  details window says links may be missing.

### 4. Three columns

![Three columns of files](assets/screens/columns.png)

[`09-file-columns.txt`](prototype/screens/09-file-columns.txt), [`10-symbol-columns.txt`](prototype/screens/10-symbol-columns.txt)

The same links, as full lists: useful when there are too many neighbors for the graph.
`f` shows who imports, the folder and what it imports. `r`, from a symbol, shows who
calls it, the symbols of the file and what it calls. A trait or interface shows who
implements it, and any other symbol where it is used, both only on the left. `← →` changes
columns; `Enter` on a side item goes to it. A symbol outside the project only shows its
path, and what its file declares in window `4`.

## Over the screen

### Search

![Search by name](assets/screens/search.png)

[`03-search.txt`](prototype/screens/03-search.txt). `/` opens a window in the center. Below
the text, up to 8 results, each with its kind (`module`, `folder`, `file`), and how many
were found. `↑ ↓` chooses and `Enter` goes to the chosen one (the first, at the start): a
file or folder opens on the folders view, and a module on its own screen. `Esc` cancels.

### Code dialog

![The code dialog, with the symbols beside it](assets/screens/code.png)

![The same with the authors, on `a`](assets/screens/authors.png)

`v` opens the code of what is in focus, large and in the center, to walk through it. It works
on every screen, also while a window is chosen, and so does a click on the structure window.

- At the top, the path, the folder, how many files import it, how many it imports and how
  much it changed.
- On the left, the symbols of the file, with the one the line is in lit. Without room for
  both, as in a terminal with 100 columns, `gO` puts the list in the place of the code.
- On the right, the code, with line numbers and the focused line lit. Of a file over 1 MB,
  only the beginning, and the last row of the dialog says so.

The keys are those of **Neovim**, as far as they go somewhere: nothing here edits. There is a
cursor on a character, three lines stay in sight around it, and a number before a key repeats it
(`5j`) or says which line (`42G`). Keys that wait for another one are on the last row of the
dialog, on the right, and `Esc` forgets them.

| Key                         | Action                                                      |
| --------------------------- | ----------------------------------------------------------- |
| `h j k l`, arrows           | Left, down, up, right. In the list, `j k` go to the next and previous symbol |
| `w` `b` `e` `ge`, `W` `B` `E` `gE` | Words; the capital ones only by spaces               |
| `0` `^` `$` `g_`, `Home` `End`, <code>&#124;</code> | Ends of the line, and a column       |
| `f` `F` `t` `T`, then `;` `,` | To a letter of the line, then again and back              |
| `+` `-`                     | Text of the next and the previous line                      |
| `{` `}` `%`                 | Empty lines, and the other bracket. `50%`: half of the file |
| `gg` `G`                    | Ends of the file, or a line                                 |
| `H` `M` `L`                 | Top, middle and bottom of the screen                        |
| `Ctrl+d` `Ctrl+u`, `Ctrl+f` `Ctrl+b`, `Ctrl+e` `Ctrl+y` | Half a page, a page (also `Space`, `PageDown`, `PageUp`), a line |
| `zt` `zz` `zb`              | Put the line at the top, in the middle, at the bottom       |
| `/`, `n` `N`                | Find, next and previous. A capital letter makes case matter |
| `*` `#`                     | Next and previous place with the word under the cursor      |
| `gd`                        | Where the word is declared: in this file or in the ones it imports. It is static, by name: of several, the first one, and a notice says how many |
| `]]` `[[`                   | Next, previous symbol                                       |
| `]c` `[c`                   | Next, previous change that is not committed                 |
| `Ctrl+o`, `Tab`             | Back to where the cursor was before a jump, also in another file, and forward. For a terminal `Tab` and `Ctrl+i` are the same key |
| `gO`, `Shift+Tab`           | From the code to the symbols and back                       |
| `Enter`                     | The links of the symbol the line is in                      |
| `Esc`, `v`                  | Close                                                       |

`:` types a command. Only those that go somewhere exist; any other gets a notice.

| Command                    | Action                                                       |
| -------------------------- | ------------------------------------------------------------ |
| `:42` `:$` `:+5` `:$-3`    | Go to a line                                                 |
| `:e file`, `:find file`    | Open a file of the project, by its path or the end of it     |
| `:/text` `:?text`          | Find, down and up                                            |
| `:noh`                     | Stop marking what was found                                  |
| `:q`, `:qa`                | Close, and quit the program                                  |

Some keys of Neovim keep the meaning they have in the rest of the program: `?` lists the keys,
`v` closes, and `a` `c` `d` `<` `>` `A` `O` are about [git](#git). The history is `gh`, that of the
line is `gl`, and the themes are `gT`, because `H`, `L` and `T` move the cursor.

With the mouse, the wheel scrolls, a click goes to a line or to a symbol, and a click outside
closes the dialog.

### Lists

![Where to start reading](assets/screens/start.png)

![Blast radius of a file](assets/screens/blast.png)

![External libraries](assets/screens/libraries.png)

![The trail of marked files](assets/screens/trail.png)

The questions about the whole project are answered with a list in the center: a title, what
the list says as a whole, and rows with the reason on the right. `↑ ↓` chooses, skipping the
headings, `Enter` opens the file on the folders view, or the module, `Esc` closes. An empty answer opens no list:
the last row says so.

| Key | List                                                                                   |
| --- | -------------------------------------------------------------------------------------- |
| `i` | Where to start: entries (with the programs the manifests declare), the most imported files, and those also changed a lot |
| `x` | Blast radius of the focus: modules reached, then files, from the closest               |
| `m` | Path: `m` marks one end, `m` on another item shows the shortest chain of imports       |
| `y` | Why there is a cycle: the imports of each link, the weakest link first                 |
| `d` | The [review](#review) of what changed, if the program was opened with `--diff` or `--pr` |
| `u` | Files that change together and do not import each other                                |
| `L` | External libraries and the modules that use them                                       |
| `z` | Files nobody imports: a suspicion, they may be loaded by name                          |
| `B` | The trail: the files marked with `b`, kept across sessions                             |

### History graph

![The commit graph](assets/screens/git.png)

The `Graph` tab of the git dialog (`G`) has one line for each commit, `●`, or `○` for a merge.
Each branch goes down its own lane, in its own color; lines branch off and join with round corners
(`╭╮╰╯`) and go on without gaps.

### Searching in the git dialog

![A list of the git dialog: the branches](assets/screens/branches.png)

`/` on the graph or on a list of commits asks git, in the whole history; `@ai` finds the commits
co-written by an assistant, which also carry its name in the lists. On the other lists it
filters what is listed, as it is typed: every word must be in the row, in any case. `Enter` keeps
the filter, `Esc` shows everything again. Only what was listed is looked in: the 100 newest pull
requests and the 50 newest runs.

### Colors of git

![The history of a file](assets/screens/history.png)

![Who works on a module](assets/screens/people.png)

In a diff, an added line has a green band and a removed one a red band; in the reader, added and
changed lines that are not committed have one too. In the lists, each person keeps one color
(never green or red), and so do the kinds of names (the one in use, local, remote, tag), `+` and `−`,
the kind of a commit (`feat:`, `fix:`…) and `#numbers`. The folders of a path are fainter than
the name of the file.

### Review

![The review: files by risk and the change beside them](assets/screens/review.png)

![Walking through the code of a file](assets/screens/review-code.png)

![Public declarations, and who names them](assets/screens/review-api.png)

![What changed between files and modules](assets/screens/review-structure.png)

![The open pull requests](assets/screens/prs.png)

![The review of a pull request, with its actions](assets/screens/pr.png)

![What the reviewers said](assets/screens/pr-talk.png)

![Approving asks first, and says what was not read](assets/screens/pr-approve.png)

![The Actions runs](assets/screens/actions.png)

![The jobs and steps of a run](assets/screens/jobs.png)

Why it is this way: [reviewing code written by AI](reviewing-ai-code.md).

The `PRs` tab of the git dialog (`G`) lists the open pull requests. `Enter` puts the one in focus
in a copy, out of the project, and opens its review there; the first time takes longer. In a copy,
the tab starts with `← Back to the project`.

The window of the review has a header **always in sight**, one labeled row each: `Status`, how the
pull request stands, as badges (approved, changes requested, not approved yet or merged, draft,
conflicts, checks and what **you** said); `Read`, a **bar of how much you read**, in files and
lines; and `Decide`, the buttons `a` approve, `x` request changes, `c` comment, `m` merge and `r`
runs, also clickable. What changed since the base is on the right of the first row. What you send
stays written in a row `Sent`, also when it is refused. The list of the `PRs` tab has a badge
for what the reviews of each pull request add up to.

The first three actions take a message of one line (optional to approve) and then ask `Yes` or
`No`, with `No` in focus. Merging shows the checks, the reviews and what stops it, offers the ways
the repository allows, and only goes on when the number of the pull request is typed.

The `Actions` tab of the git dialog lists the newest runs (`✓` passed, `✗` failed, `●` running,
`○` waiting). `Enter` shows the jobs of a run with their steps, and `Enter` on a failed job the end
of its log. While something runs, it updates by itself. `r`, in the review of a pull
request, lists those of its last commit.

**The program opens here** when something changed: since the current branch left the
**default branch of the repository**, with what is not committed. Its name is never assumed: the remote says it
(`refs/remotes/<remote>/HEAD`, or asking the remote for up to 5 seconds if that is missing), and without a
remote `init.defaultBranch` of git does. Without a change it opens on the map and says so, and `Esc` goes there from the review. Who is already looking at
something when the comparison ends is not interrupted. `--diff` and `--pr` choose what to compare with.

`d` opens it again and lights the modules on the map. Below the fixed part, **tabs**, each with how much it has (`← →`, `Tab`, `1` to `5` or a click):

1. **Summary**, where it opens, all of it in one screen:
   - the size, when it is more than one sitting of 400 new lines of code, and the commits written
     with an assistant;
   - **what may go wrong**: the alerts by kind, `✗` serious first and then `⚠` to look at, each kind
     with **why it matters** and up to 5 places; the [list](#alerts) is below;
   - the new lines that no test ran;
   - **read in this order**: up to 7 files, the riskiest first, with their reasons;
   - the files that need **no reading** (generated, only formatting, only moved, only imports), folded
     into one row that `Enter` unfolds;
   - the **questions only a person can answer**;
2. **Files**: all the files to read, **the riskiest
   first** (`o` changes to the **order of reading**, what is used first, and back); then the files
   that need no reading; and what was deleted or is not code. `Enter` goes to the code (below), and `Space`
   marks the whole file as read;
3. **API**: the public declarations removed or changed, with the files that name them;
4. **Structure**: what is **new**, the worst first (cycles, imports that the rules forbid,
   dependencies between modules, external libraries), the new imports and the ones that are gone,
   the files without a test, the copied code and the modules that import what changed;
5. **Talk**, only of a pull request: its description, its reviewers and its comments.

From 110 columns inside of the window, **the list takes the left half and the right one shows the
file in focus**: its path, why to look at it and what changed. There the list only has the name and
what stands out (`⚠` clues, `api`, comments, new lines). Narrower, the list is alone and has the
reasons.

**`Enter` puts the keys on that code**, without leaving the review, and it takes most of the
window: `↑ ↓`, `j k`, `PgUp PgDn`, `Ctrl+d u`, `g G` and the wheel move; `]` and `[` go to the
next and previous change; `Space` marks the stretch as read; **`f`** (or `Enter` again) shows the
**whole file**, with the changes in place, and back; `Esc` or `←` returns to the list. A click on
the code does the same as `Enter`. Narrower than 110 columns, `Enter` opens the changes in a
window.

In the changes of the review, **`Space` marks the stretch in focus as read** (there it does not
scroll a page): it folds into one
row and the focus goes to the next one not read; `Space` on that row unfolds it. A stretch keeps
its mark while the rest of its file changes, so coming back shows only what is new. In the column before the paths, `○` is a
file not read, `◐ 2/5` one read in part and `✓` one read. `⚠` on a new line is a clue and `○` a line that
no test ran.

Approving or merging with files not marked as read says so.

#### Alerts

An alert needs evidence in the code; in doubt, nothing is said. Generated files, such as
`*Designer.cs`, are never told of, nor used as the original of a copy.

| Alert | Told when |
| ----- | --------- |
| ✗ a secret in the code | The shape of a known key; or a name such as `password` with a value that looks like one, out of tests |
| ✗ calls to the old one are left | A call in a file that did not change fitted the declaration before, by how many arguments it has, and fits none of now |
| ✗ breaks a rule, ✗ new cycle | From the imports. A cycle inside a module is not told where files see each other by package, as in C# |
| ✗ a test is gone | No other test has its name or half of its lines, and what it tested was not removed too |
| ✗ a test checks less, ✗ or something weaker | The same test has fewer checks, or more that only say that there is something |
| ✗ a test is skipped | |
| ✗ an error is dropped | An empty handler, also when it was emptied, without a comment and out of tests |
| ✗ not written yet | `todo!()`, `NotImplementedException` |
| ⚠ a copy of a function | 6 lines or more, and 70% of a new function, are in another file, out of tests |
| ⚠ a new dependency | No manifest of the project had it, in any version |
| ⚠ a warning is silenced | Without saying why, out of tests |
| ⚠ the pipeline changed, ⚠ left to be done | `TODO:` and `FIXME` in comments. `TODO` alone is a word in Portuguese and Spanish |

Tests, dropped errors and calls need a language that says [what to look
for](languages.md#what-the-review-looks-for): Rust, TypeScript, JavaScript and C#.

### Trend

![The trend of the last 8 weeks](assets/screens/trend.png)

The `Trend` tab of the git dialog (`G`) has a row for each of the last 8 weeks, the newest first:
files and lines of code (without generated files), long files, repeated lines and files in cycles, each with how much it
grew. It reads old versions, so it takes a while. `tscope trend` prints the same.

### Themes

![Choosing a theme](assets/screens/themes.png)

`T` lists the themes, those of the program and those of the user, over whatever is on the screen,
also the code. Nothing darkens: the screen takes the colors of the theme in focus, to see it before
choosing. They are many: `/` leaves only those with what is typed in the name, and `Esc` brings the
others back. `Enter` keeps it for the next sessions and `Esc` goes back to the one before. Beside each
name there is a sample of its colors, and `yours` if it is a file of the user. A file with a mistake
is in the list with the reason, and never in focus. Opening the list reads the files again, so
whoever writes a theme sees it with `T`. The format is in [integrations](integrations.md#themes).

### Keys dialog

![Every key, in pages](assets/screens/keys.png)

`?` lists every key in pages, by subject: `Explore`, `Questions`, `Code`, `Authors`
(who changed the code in the dialog, and when), `Git` and `Windows`.
It opens on the page about what is on the screen; `← →` or `Tab` change it, and any other key
closes it. The last row has only the few keys that matter at that moment, never cut in half:
the last ones are left out if they do not fit, and `? all keys` is always there.

## Git

What GitLens does in an editor, as far as it **only reads**. What changes the repository
(checkout, stash, rebase), needs an account or a network, or uses AI is left out.

- **Details window**: the last commit on what is in focus, with its author and how long ago, and
  who works there, when there is more than one. On a symbol, the same about its own lines.
- **Code dialog**: at the end of the focused line, who changed it last, when and why.
  - `a` shows the author and the age beside every line, once for each group of the same commit,
    brighter when newer. `c` opens the commit of the line.
  - A mark beside the number tells the lines that are not as in the last commit: green added,
    yellow changed, and red where something was removed below.
  - `<` and `>` go to an older and a newer version of the file, through its renames. `d` shows
    what changed in the version on the screen: its commit or, on the disk, what is not committed.
  - `gl` lists the commits that touched the line, and `gh` those of the file.
- **History** (`H`): the commits that touched what is in focus, from the newest, with the lines
  added and removed and, above, how they spread over time. On the contents screen, those that
  touched the lines of the symbol.
- **People** (`A`): who made commits on what is in focus, how many, and when was the last one.
  `Enter` lists the commits of that person there.
- On these two lists, the other key changes the list and keeps the subject, and the same key
  again widens it to the whole project, or narrows it back.
- **Git dialog** (`G`), with views that `← →` change: `Graph` (commits of all the branches with
  their lines), `Changes` (what is not committed), `Branches`, `Remotes`, `Tags`, `Stashes`,
  `Worktrees` and `People`. `Enter` opens the commits, or the changes, of the row.
- On any of these lists, `c` compares the branch, tag or commit of the row with the current
  branch: commits only here, only there, and files changed. `/` searches commits in all the
  branches: by message or, starting with `@`, by person, `?` file, `~` what was added or removed,
  `#` hash.
- **Commit**: the message, the files and the lines, `+` added and `−` removed. It opens where the
  file it came from starts; the message is above. `]` `[` go to the next and the previous file,
  and `Enter` goes to the file.
- `Esc` goes back one step at a time: from the commit to the list, and from it to the one before.
- `O` opens the file, with its line, or the commit on the site of the repository, in the browser.

## Keys

In the code dialog, in the search and while a window is chosen, some keys change meaning: see
their sections. Everything also works with the [mouse](#mouse).

| Key                   | Action                                   | Where              |
| --------------------- | ---------------------------------------- | ------------------ |
| `← ↑ ↓ →`, `h j k l`  | Move the focus                           | All                |
| `Enter`               | Open, center or go                       | All                |
| `Esc`, `Backspace`    | Go back, step by step                    | All                |
| `/`                   | Search                                   | All                |
| `Shift`+`↑ ↓`, `J K`  | Look around, without moving the focus    | Graphs and contents |
| `PageUp` `PageDown`   | The same, a page at a time               | Graphs and contents |
| `Home` `End`          | The same, to the beginning or the end    | Graphs and contents |
| `+` `-`               | Zoom                                     | Graphs             |
| `?`                   | All the keys                             | All                |
| `t` `g` `s`           | Folders, imports, contents               | Module and file    |
| `f`                   | Three columns of files                   | Module and file    |
| `r`                   | Three columns of the symbol              | Contents           |
| `n` `p`               | Next, previous file                      | File               |
| `Tab` `Shift+Tab`     | Next, previous folder                    | File               |
| `]` `[`               | Next, previous module                    | File               |
| `c`                   | Heat map                                 | Map and module     |
| `i` `u` `L` `z` `d`   | The [lists](#lists) about the project    | All                |
| `x` `m`               | Blast radius and path                    | All                |
| `y`                   | Why there is a cycle                     | A module with `⇄`  |
| `H` `A`               | History and people of what is in focus   | All; `gh` `A` in the code dialog |
| `G`                   | Git dialog                               | All                |
| `O`                   | Open on the site of the repository       | A file or a commit |
| `a` `c` `d` `gl`      | Authors, commit of the line, changes, history of the line | Code dialog |
| `<` `>`               | Older and newer version                  | Code dialog        |
| `b` `B`               | Mark the file in the trail, show it      | A file; all        |
| `1` `2` `3` `4`       | Show or hide a window                    | All; `3` in a file |
| `v`                   | Code dialog                              | All                |
| `w`                   | Choose a window, to move or resize it    | All                |
| `0`                   | Put the windows back                     | All                |
| `T`                   | Choose a [theme](#themes)                | All; `gT` in the code dialog |
| `R`                   | Scan again                               | All                |
| `:q` `:qa`, `Ctrl+C`  | [Quit](#quitting)                        | All                |
| `o`                   | Open in the [editor](#editor)            | All                |
| `Space`               | Mark a file, or a stretch, as read       | In the review |
| `e`                   | Go to the editor cursor                  | All; not in the code dialog, where it is a motion |

### Editor

The right of the first row says which one was found: `● neovim`, `● vs code` or `○ no editor`.
It is a Neovim on the same project, wherever the explorer runs, and VS Code inside of its terminal.

- `o` opens what is on the screen: the line and column of the cursor in the code dialog, the line
  of the symbol in focus, or the file. With only terminals, Neovim opens it in another tab.
- `e` goes to the file where the cursor of Neovim is, in its folder, or at the symbol of that line
  if the screen was showing the inside of a file. `Esc` comes back. VS Code does not tell.
- With Neovim, its language server answers, and the explorer starts none: the activity window says
  `using the language server of the editor`.
- What cannot be done is said on the last row.

### Mouse

| Where                         | What a click does                                                  |
| ----------------------------- | ------------------------------------------------------------------ |
| Card of a graph, symbol of the contents | Chooses it, and nothing moves. On the one in focus, what `Enter` does: opens it, or its group |
| Columns                       | In the middle, chooses. On a side, goes there                      |
| Path on the first row         | Goes to that folder or module, or to the map from the project      |
| Tabs, `↑ more`, `↓ more`      | The other view, a page                                             |
| Last row, and the `?` dialog  | What the key does. In the dialog, a key that does nothing where you were says so |
| Row of the search or of a list | Goes there. On a count of hidden rows, shows them                 |
| Theme                         | Tries it. On the one in focus, keeps it                            |
| Changes of a commit           | On the name of a file, goes to it                                  |
| Name in the details, entry of the folder | Goes there                                              |
| Structure window              | Opens the code on that line, or goes to the file                   |
| Border of a window            | On its number, hides it. On a key, what it does. Dragging, resizes it |
| Out of a dialog               | Closes it                                                          |

- The **right button** goes back, as `Esc`.
- The **wheel** scrolls what is under the pointer, or walks through the list. With `Ctrl`, it zooms.
- While a window is chosen with `w`, a click chooses another one, and on the same one it ends that.
- To select text with the mouse, most terminals ask for `Shift` (in iTerm2, `Option`).

### Quitting

`:q` closes what is open over the screen or, with nothing open, the program, as in Neovim. `:qa`
quits from anywhere, and so does `Ctrl+C`. `q` alone only says so: it was too easy to leave by
accident. `:` types a command on the last row, and `Esc` gives up.

Differences from the prototype: `f` switched folders on the imports screen (now it is
`Tab`); and `s` opened the three symbol columns directly (now it is `s` and then `r`).
