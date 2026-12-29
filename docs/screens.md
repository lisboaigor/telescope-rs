# Screens

Each screen has a reference in [`prototype/screens/`](prototype/screens), 150
columns by 42 rows. **Copy the composition and the meaning, not the fixed
positions**: the real TUI adapts to the terminal. The references are in Portuguese;
the product is in English, with the labels given here. Later decisions of the owner
changed what the references show: the only light around things is their own border, there
is no row of shortcuts, and the windows are tiles that never cover the graph. Since [ADR 0009](adr/0009-one-screen-for-every-level.md) the screens 1, 2, 4, 5, 6 and 7 of the prototype are a single one. Where they differ, this document wins.

## Look

Futuristic software, made only of characters and colors: neon over deep space, and
planes one above the other. There are four, from the deepest to the highest:

1. **Space**: almost black blue, slightly lighter towards the bottom, with a faint grid
   of dots.
2. **Stage**: rows, lines and cards. It has no frame, only lit corners (`┏━━`) and its title. The dots of
   the space show through it, away from the text and the cards.
3. **Windows**: details, code, activity and, on the contents of a file, the list of the
   folder.
4. **Overlay**: the search, the lists, the code dialog and the keys. The screen behind it
   darkens.

Windows have **their own surface**, lighter than space, and are beside the stage, never over it.
Only the overlay floats. Nothing is drawn around them.

On the contents of a file, a **card** is a thin rounded line (`╭─╮`) and text, **without a fill**. The line runs through
the middle of its cells, and a cell has a single background: a fill would either go past the
line or stop short of it. The **focused** one has its line and its name in the color of the
selection, the name in bold. Windows and dialogs have a border, heavy (`┏━┓`) on
the chosen window and on what opens over the screen.

The focused row has its own surface while the keys are there, and a row linked to it takes the
color of the link.
The border of a window goes from cyan to violet, from left to right. Colors come from the [theme](#themes); where they differ from the prototype, the theme wins.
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
| `3` | Folder   | The files of the folder. Only on the contents and the imports of a file | On the left, closed on the imports |
| `4` | Structure | What the file in focus declares, with the line of each   | On the right |

- Title on the border, on the left; its number, on the right.
- The number shows or hides it. Below 130 columns, the ones that start on the right start
  hidden. On a [level](#1-a-level-initial) that is below 190, because its three columns need the
  width, and it says the essential about the focus by itself.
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

**Tiles.** The stage and the windows divide the screen: nothing is over anything else, and
what one leaves the others take. There is an empty row or column between two of them. At the
start the folder is on the left, the stage in the middle, and the details, the structure and the
activity are on the right, one below the other. The structure and the folder fill their column;
the details and the activity take what their content needs. The windows give way to the stage
until it has 60 columns by 23 rows, down to 25 columns by 5 rows each. If not even that fits,
the stage shrinks, down to 44 by 16. With less than that a window does not open, or, if the user
asked for it, another one gives its place and a notice says which. In a wide window, the lists
of the details go side by side.

**Only what looks into something floats**, over a darkened screen, and it closes with `Esc`: the
code, a commit, the lists, the search, the themes and the keys. Nothing is dragged.

**With the keys.** `w` chooses a window, `w` again the next one, and after the last one the stage.
The chosen tile has a heavy border. While the mode is `WINDOW`, the keys below act on it, and the
others do not reach the stage.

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
leaves the ones it was with and takes the whole side. The stage is pushed like the others. A
hidden window keeps its place and comes back to it.

## Drawing rules

- On a level, from left to right: `▲` who uses, the focus among what is beside it, `▼` what is used.
- Only the links of the **focused item** appear. Drawing them all becomes noise.
- No line runs over a name.
- The rows of a level keep their order whatever the focus is: what uses is above what is used, and those
  that are linked are close. Nothing moves when the focus does, except the two sides.
- The line says how strong a link is, next to the strongest one of its side: thick (`━`) from half
  of it on, dotted (`┄`) up to a tenth of it, and thin otherwise. With few imports in all of them
  every line is thin.
- The rows of a side join in one trunk, which meets the focus. A side is centered on the focus, as far
  as the room goes.
- On the contents of a file, a card is **as wide as its name**, between a narrowest and a widest width. A
  longer name takes more lines, broken after `_`, `-`, `.`, `/` or before a capital letter; what still
  does not fit ends in `…`.
- Whoever draws asks the theme for a color by its meaning. In `neon`: cyan is focus; magenta comes in; yellow
  goes out; red is a cycle. The meaning also appears in `▲ ▼ ⇄`, never only in the
  color.
- On the details window, each link has a bar relative to the largest one of its list.
- An empty list says it is empty (`none`).
- A name that does not fit ends in `…`; a path that does not fit **starts** with `…`.
- Text width is measured in cells (`ratatui::text::Span::width`), not in bytes.

## Looking around

What is taller than the stage scrolls, with how many rows are missing above and below. The focus is always
in sight, as close to the middle as it can be. On a level and on the contents you can also **look around
without moving the focus**: the wheel, `Shift`+`↑ ↓` or `J` `K`, `PageUp` and `PageDown`, and `Home` and
`End`. The two sides stay, so that the links of the focus are still there. Moving the focus brings it back
into sight. Where there is nothing to scroll, the wheel walks through the list.

## The screens

### 1. A level (initial)

![A file among what is beside it: who uses it on the left, what it uses on the right](assets/screens/rows.png)

![A link being followed, with the parts that hold it](assets/screens/link.png)

There is a single screen to walk through the project, at every level: the project, its areas, its modules,
their folders and the files ([ADR 0009](adr/0009-one-screen-for-every-level.md)). It starts as a
[graph](#the-graph-of-a-level); `f` changes to rows. The path, the strip at the bottom and what counts are
the same in both; the columns and how to move among them, below, are of the rows.

- **On top, the path**, with what each step is below it. The last one is what is open.
- **In the middle, what is inside** of it, one row each: the name and, on the right, how many files. What
  uses is above what is used. A dotted line starts each layer: what is below it is used by something in
  the group right above, so the first group is where things start and the last one is the base. The
  first line in sight says so, `used by what is above`. At the end, under `no link here`,
  what has no link to the others. At the project, the lines have the names of the layers, if the project
  [names them](integrations.md#rules). The row in focus has `▶`, and those linked to it `▲` (uses it), `▼`
  (is used by it) or `⇄` (both).
- **On the left, who uses the focus, and on the right, what it uses**, with how many imports, from the
  strongest link. First what is in the open level and then, under `outside of here`, the rest, with the
  place it is in before its name. What is far is told by its largest part: the user of a file that is in
  another module is that module.
- **At the bottom**, about what the keys act on: the path, how much it changed, how much it is used and
  what it says about itself or, without that, its last commit. The details window, when it is open, says
  that and more, so this goes away.

How to move:

- `↑ ↓` goes through what is inside. `←` goes to who uses the focus and `→` to what it uses, and there
  `↑ ↓` chooses a link.
- `Enter` goes into the focus. On a file, it opens its contents. On a link, it follows it, and so does the
  same arrow again: the other end is the new focus, in its own level.
- `Esc` comes back from a side to the middle, and from there goes out to the level above, with the focus on
  where it was. `Backspace` undoes the last step, whatever it was.
- A level opens with the focus on the part with the most links, or on the one the user comes from.
- **A link that is followed stays in sight** on the right of the path: `▲ who uses core`. Down the levels,
  the parts that hold those imports say `● 12`, and the focus goes to the one with the most. A click on
  it, following another link or `Esc` at the project drop it.

What counts:

- **Areas** appear when there are more than 12 modules. They come from the dots in the names, if most have
  them (`Shop.Orders.Api`), and otherwise from the folders the modules are in. What all the names share is
  left out, and an area with a single thing in it is not one. A module with the name of its area is
  `(module)`.
- Folders that only lead to another one are skipped, and what is left out is part of the name.
- The project name in front of a module name is left out: in the project `shop`, `shop-core` is `core`.
  The details window has the full name.
- A module in a cycle carries `⇄` after its name. A Rust module and what is inside of it (`git.rs` and
  `git/log.rs`) use each other all the time and are one subject: that is not a cycle, unless the way back
  goes through something outside of the module.
- In Rust, a `mod name;` is not a link here: it only says where a file is, which the level already shows.
- **Heat** (`c`): on the right of the row, its changes in the window, in a color relative to the most active
  one of the level. A change is a commit touching a file: a commit that touches 5 files counts 5, so it is
  not called a commit.
- **Lit files**: after `x` or `d`, the parts with what is reached or changed say how many files, `◉ 3`, at
  every level, and the title says why. After `d`, those that the changes reach say `○ 2`. `Esc` at the
  project turns the lights off.
- The details of a module start with what it says about itself: the description in its manifest, or else
  the first paragraph of its `README.md`, or of the `//!` of its main file. Then come the public names of
  the main file, after `offers`.

### The graph of a level

![The modules of the project as a graph](assets/screens/map.png)

![A file of a folder, with the lines to who uses it and to what it uses](assets/screens/module.png)

![A folder inside of another module](assets/screens/folder.png)

![The heat map: changes of each part](assets/screens/heat.png)

![A folder of a Python project, with long names](assets/screens/python.png)

What is inside the open level is drawn as a graph. `f` changes to the rows, and `f` again brings the
graph back
([ADR 0010](adr/0010-the-graph-as-a-format.md)). The choice is kept for the next time, in `config.toml`.

- One card for each part, in the same layers as the rows, from top to bottom, with the name
  of each layer on the left. A card says how many files it has or, for a file, `▲` how many import it and
  `▼` how many it imports; if it is linked to the focus, `▲ used N`, `▼ uses N` or `⇄ cycle N`; one step
  further, `▲▲` or `▼▼ indirect`. Heat and lit files take the place of that.
- Lines only from the focus, a trunk up and a trunk down. Thick from half of the strongest link on, and
  dotted up to a tenth of it, as on the rows.
- `← →` walks through the row of cards and `↑ ↓` to the closest one above or below. `Enter`, `Esc`,
  `Backspace`, the path and the pin work as on the rows. There are no sides: to follow a link, `f`.
- A drawing taller than the stage scrolls, with `↑ more` and `↓ more`; the wheel and `J K` look around.

### 2. The file by itself: imports and contents

![Imports: every file that imports it, its folder and every file it imports](assets/screens/imports.png)

![Contents: the types of the file and their members](assets/screens/contents.png)

The tabs `t map`, `g imports`, `s contents` are on the first row of the stage. Switching tabs keeps the
file. They replace each other, so `Esc` leaves the file instead of walking back through them. `t` shows the
file on its level. Window `3` lists the folder.

**Imports (`g`)**: [`09-file-columns.txt`](prototype/screens/09-file-columns.txt)

- Three columns: **every** file that imports it, its folder, and every file it imports, one by one. It is
  where the far links of a level are told by name.
- `← →` changes columns. `Enter` on a side puts that file in the center, and `Esc` undoes it. In the
  middle, it shows the contents.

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

### 3. Links of a symbol

[`10-symbol-columns.txt`](prototype/screens/10-symbol-columns.txt)

`r`, from a symbol, shows who calls it, the symbols of the file and what it calls. A trait or interface
shows who implements it, and any other symbol where it is used, both only on the left. `← →` changes
columns; `Enter` on a side item goes to it. A symbol outside the project only shows its path, and what its
file declares in window `4`.

## Over the screen

### Search

![Search by name](assets/screens/search.png)

[`03-search.txt`](prototype/screens/03-search.txt). `/` opens a window in the center. Below
the text, up to 8 results, each with its kind (`module`, `folder`, `file`), and how many
were found. `↑ ↓` chooses and `Enter` goes to the chosen one (the first, at the start): it
is in focus among what is beside it. `Esc` cancels.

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
| `Ctrl+o`, `Tab`             | Back to where the cursor was before a jump, also in another file, and forward. For a terminal `Tab` and `Ctrl+i` are the same key; without a jump to go forward to, it goes to the symbols |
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
headings, `Enter` goes to the file or the module, among what is beside it, `Esc` closes. An empty answer opens no list:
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
choosing. The list has two tabs, `Dark` and `Light`, changed with `Tab` or a click: it opens on the
kind of the current theme, so that walking through it never flashes the screen from one to the other.
They are many, and many are variants of one package, so first comes the group: `gruvbox`,
`github`, `catppuccin`, with how many it has, on the right. `Enter` or `→` opens it, and `Esc`, `←` or
`Backspace` goes back to the groups. A theme with no other of its kind is in the first list. The group
comes from the name: `gruvbox-mine` is with `gruvbox`. `/` looks in every group of the tab and leaves only the
themes with what is typed in their names, and `Esc` brings the others back. `Enter` on a theme keeps it for the next sessions and `Esc` goes back to the one before. Beside each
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
| `← ↑ ↓ →`, `h j k l`  | Move the focus. On the rows of a level, `←` is who uses it and `→` what it uses | All |
| `Enter`               | Go in, follow the link or open           | All                |
| `Esc`                 | Go out: of the side, of the level or of what is open | All    |
| `Backspace`           | Undo the last step                       | All                |
| `/`                   | Search                                   | All                |
| `Shift`+`↑ ↓`, `J K`  | Look around, without moving the focus    | Levels and contents |
| `PageUp` `PageDown`   | The same, a page at a time               | Levels and contents |
| `Home` `End`          | The same, to the beginning or the end    | Levels and contents |
| `?`                   | All the keys                             | All                |
| `t` `g` `s`           | Its place on the map, imports, contents  | File               |
| `r`                   | Three columns of the symbol              | Contents           |
| `n` `p`               | Next, previous file                      | File               |
| `Tab` `Shift+Tab`     | Next, previous folder                    | File               |
| `]` `[`               | Next, previous module                    | File               |
| `f`                   | A level as a graph or as rows            | Levels             |
| `c`                   | Heat map                                 | Levels             |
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
- `e` goes to the file where the cursor of Neovim is, among what is beside it, or at the symbol of that line
  if the screen was showing the inside of a file. `Backspace` comes back. VS Code does not tell.
- With Neovim, its language server answers, and the explorer starts none: the activity window says
  `using the language server of the editor`.
- What cannot be done is said on the last row.

### Mouse

| Where                         | What a click does                                                  |
| ----------------------------- | ------------------------------------------------------------------ |
| Row of a level, symbol of the contents | Chooses it, and nothing moves. On the one in focus, what `Enter` does |
| Columns                       | In the middle, chooses. On a side, goes there                      |
| Path of the level, and on the first row | Goes there                                               |
| `▲ who uses …`, on a level    | Stops following that link                                          |
| Tabs, `↑ more`, `↓ more`      | The other view, a page                                             |
| Last row, and the `?` dialog  | What the key does. In the dialog, a key that does nothing where you were says so |
| Row of the search or of a list | Goes there. On a count of hidden rows, shows them                 |
| Theme, or group of themes     | Tries it. On the one in focus, keeps or opens it                   |
| Changes of a commit           | On the name of a file, goes to it                                  |
| Name in the details, entry of the folder | Goes there                                              |
| Structure window              | Opens the code on that line, or goes to the file                   |
| Border of a window            | On its number, hides it. On a key, what it does. Dragging, resizes it |
| Out of a dialog               | Closes it                                                          |

- The **right button** goes back, as `Esc`.
- The **wheel** scrolls what is under the pointer, or walks through the list. Over a side of a level, it walks
  through that side.
- While a window is chosen with `w`, a click chooses another one, and on the same one it ends that.
- To select text with the mouse, most terminals ask for `Shift` (in iTerm2, `Option`).

### Quitting

`:q` closes what is open over the screen or, with nothing open, the program, as in Neovim. `:qa`
quits from anywhere, and so does `Ctrl+C`. `q` alone only says so: it was too easy to leave by
accident. `:` types a command on the last row, and `Esc` gives up.

Differences from the prototype: `f` switched folders on the imports screen (now it is
`Tab`); and `s` opened the three symbol columns directly (now it is `s` and then `r`).
