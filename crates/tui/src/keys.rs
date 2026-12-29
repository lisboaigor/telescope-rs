//! What each key does, for whoever is looking for one: the few that matter now, on the last
//! row, and all of them, in the keys dialog. The keys themselves are in [`crate::keymap`].

use crate::selection;
use crate::state::dialogs::Page;
use crate::state::dialogs::ThemeRow;
use crate::state::{App, Screen};

/// Some keys and what they do.
pub type Keys = &'static [(&'static [&'static str], &'static str)];

/// Keys about the same thing.
#[derive(Debug, Clone, Copy)]
pub struct Section {
    /// What they are about.
    pub title: &'static str,
    /// The keys.
    pub keys: Keys,
    /// Where they work.
    pub place: Place,
}

/// Where a key works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// With nothing over the screen.
    Screen,
    /// In the code dialog.
    Code,
    /// On a list from git.
    List,
    /// On the review of the changes.
    Review,
    /// On the changes of a commit.
    Changes,
    /// While a tile is chosen.
    Window,
    /// Inside of something being typed.
    Text,
}

/// Where the keys go now, apart from the keys dialog.
#[must_use]
pub fn place(app: &App) -> Place {
    let is_typing = |typing: bool, place| if typing { Place::Text } else { place };
    if app.picker.is_some() || app.search.is_some() || app.command.is_some() {
        Place::Text
    } else if app.commit.is_some() {
        Place::Changes
    } else if let Some(panel) = &app.panel {
        // On a list of answers the other keys work as if it was not there.
        let is_git = panel.list.is_some() || panel.tab.is_some() || app.reader.is_some();
        let place = match (is_git, &panel.review) {
            (true, _) => Place::List,
            (false, Some(_)) => Place::Review,
            (false, None) => Place::Screen,
        };
        is_typing(panel.typing.is_some(), place)
    } else if let Some(reader) = &app.reader {
        is_typing(reader.typing.is_some(), Place::Code)
    } else if app.windows.is_busy() {
        Place::Window
    } else {
        Place::Screen
    }
}

const fn section(title: &'static str, place: Place, keys: Keys) -> Section {
    Section { title, keys, place }
}

/// The page about what is on the screen.
#[must_use]
pub fn page_about(app: &App) -> Page {
    let is_git = |app: &App| app.panel.as_ref().is_some_and(|panel| panel.list.is_some());
    if app.picker.is_some() {
        Page::Windows
    } else if app.commit.is_some() || is_git(app) {
        Page::Git
    } else if app.panel.is_some() {
        Page::Questions
    } else if app.reader.is_some() {
        Page::Code
    } else if app.windows.is_busy() {
        Page::Windows
    } else {
        Page::Explore
    }
}

/// The sections of a page, in two columns.
#[must_use]
pub const fn sections(page: Page) -> [&'static [Section]; 2] {
    match page {
        Page::Explore => [&EXPLORE.0, &EXPLORE.1],
        Page::Questions => [&QUESTIONS.0, &QUESTIONS.1],
        Page::Code => [&CODE.0, &CODE.1],
        Page::Lines => [&LINES.0, &LINES.1],
        Page::Git => [&GIT.0, &GIT.1],
        Page::Windows => [&WINDOWS.0, &WINDOWS.1],
    }
}

const EXPLORE: ([Section; 2], [Section; 2]) = (
    [
        section(
            "Move",
            Place::Screen,
            &[
                (&["↑", "↓"], "what is beside the focus"),
                (&["←"], "who uses it"),
                (&["→"], "what it uses"),
                (&["h", "j", "k", "l"], "the same"),
                (&["enter"], "go in, or follow the link"),
                (&["esc"], "go out, also right click"),
                (&["backspace"], "undo the last step"),
                (&["/"], "search by name"),
            ],
        ),
        section(
            "Look around",
            Place::Screen,
            &[
                (&["wheel"], "scroll, without the focus"),
                (&["shift ↑↓", "J", "K"], "the same"),
                (&["PgUp", "PgDn"], "a page at a time"),
                (&["Home", "End"], "to the ends"),
            ],
        ),
    ],
    [
        section(
            "See the file as",
            Place::Screen,
            &[
                (&["t"], "map: where it is"),
                (&["f"], "map: rows or graph"),
                (&["g"], "imports, file by file"),
                (&["s"], "contents"),
                (&["v"], "code"),
                (&["r"], "links of the symbol"),
            ],
        ),
        section(
            "Go to the next",
            Place::Screen,
            &[
                (&["n", "p"], "file, and previous"),
                (&["tab", "shift tab"], "folder, and previous"),
                (&["]", "["], "module, and previous"),
            ],
        ),
    ],
);

const QUESTIONS: ([Section; 2], [Section; 2]) = (
    [
        section(
            "About the project",
            Place::Screen,
            &[
                (&["i"], "where to start reading"),
                (&["c"], "heat: where the code changes"),
                (&["d"], "review of what changed"),
                (&["space"], "mark as read, in the review"),
                (&["u"], "what changes together, unlinked"),
                (&["L"], "external libraries"),
                (&["z"], "files nobody imports"),
            ],
        ),
        section(
            "In the review",
            Place::Review,
            &[
                (&["←", "→"], "tabs, also tab and 1 to 5"),
                (&["o"], "by risk, or in order of reading"),
                (&["enter"], "to the code beside the list"),
                (&["f"], "the whole file, or what changed"),
                (&["]", "["], "there: next change"),
                (&["a"], "approve the pull request"),
                (&["x"], "request changes"),
                (&["c"], "comment"),
                (&["m"], "merge"),
                (&["r"], "runs of its last commit"),
            ],
        ),
    ],
    [
        section(
            "About what is in focus",
            Place::Screen,
            &[
                (&["x"], "how far a change reaches"),
                (&["m"], "path: here, and m on the other"),
                (&["y"], "why there is a cycle"),
            ],
        ),
        section(
            "Trail",
            Place::Screen,
            &[
                (&["b"], "mark or unmark the file"),
                (&["B"], "places you marked"),
            ],
        ),
    ],
);

const CODE: ([Section; 2], [Section; 2]) = (
    [
        section(
            "Move the cursor, as in Neovim",
            Place::Code,
            &[
                (&["h", "j", "k", "l"], "also the arrows"),
                (&["w", "b", "e", "g e"], "words, and back"),
                (&["W", "B", "E", "g E"], "the same, only by spaces"),
                (&["0", "^", "$", "g _"], "ends of the line"),
                (&["f", "t", "F", "T"], "to a letter of the line"),
                (&[";", ",", "|"], "again, back, a column"),
                (&["+", "-"], "text of the next line"),
                (&["{", "}", "%"], "empty line, and pair"),
                (&["g g", "G"], "ends of the file. 42G: line"),
                (&["H", "M", "L"], "top, middle, bottom"),
            ],
        ),
        section(
            "Scroll",
            Place::Code,
            &[
                (&["ctrl d u"], "half a page"),
                (&["ctrl f b"], "a page, also space"),
                (&["ctrl e y"], "a line, also the wheel"),
                (&["z t", "z z", "z b"], "put the line there"),
            ],
        ),
    ],
    [
        section(
            "Go to",
            Place::Code,
            &[
                (&["v"], "open and close the code"),
                (&["/", "n", "N"], "a text, and the next"),
                (&["*", "#"], "the word under the cursor"),
                (&["g d"], "its declaration"),
                (&["] ]", "[ ["], "next, previous symbol"),
                (&["] c", "[ c"], "next, previous change"),
                (&["g O", "shift tab"], "list of symbols"),
                (&["enter"], "links of the symbol"),
                (&["ctrl o", "tab"], "back from a jump, forward"),
            ],
        ),
        section(
            "Commands",
            Place::Code,
            &[
                (&[":"], "42, $, +5: a line"),
                (&[":e"], "a file, by its name"),
                (&[":noh"], "stop marking what was found"),
                (&[":q", ":qa"], "close, and quit"),
            ],
        ),
    ],
);

const LINES: ([Section; 1], [Section; 1]) = (
    [section(
        "Who and when, in the code",
        Place::Code,
        &[
            (&["a"], "authors of the lines"),
            (&["c"], "commit of the line"),
            (&["g l"], "history of the line"),
            (&["g h"], "history of the file"),
            (&["A"], "people of the file"),
        ],
    )],
    [section(
        "Versions",
        Place::Code,
        &[
            (&["<", ">"], "older, and newer"),
            (&["d"], "what changed in this one"),
            (&["O"], "open on the site"),
            (&["g T"], "themes, from the code"),
        ],
    )],
);

const GIT: ([Section; 2], [Section; 2]) = (
    [
        section(
            "Anywhere",
            Place::Screen,
            &[
                (&["G"], "graph, branches, stashes, people…"),
                (&["H"], "history of what is in focus"),
                (&["A"], "people who work on it"),
                (&["O"], "open on the site"),
            ],
        ),
        section(
            "On a list",
            Place::List,
            &[
                (&["enter"], "commits, or changes, of the row"),
                (&["c"], "compare it with this branch"),
                (&["/"], "search commits, or filter the list"),
                (&["H", "A"], "again: the whole project"),
                (&["←", "→"], "other views of G"),
            ],
        ),
    ],
    [
        section(
            "Search commits by",
            Place::Text,
            &[
                (&["text"], "message"),
                (&["@"], "person"),
                (&["?"], "file"),
                (&["~"], "what was added or removed"),
                (&["#"], "hash"),
                (&["@ai"], "with an assistant"),
            ],
        ),
        section(
            "On the changes",
            Place::Changes,
            &[
                (&["]", "["], "next and previous file"),
                (&["enter"], "go to the file"),
                (&["esc"], "back to the list"),
            ],
        ),
    ],
);

const WINDOWS: ([Section; 1], [Section; 2]) = (
    [section(
        "Show or hide",
        Place::Screen,
        &[
            (&["1"], "details"),
            (&["2"], "activity"),
            (&["3"], "files of the folder"),
            (&["4"], "structure, or code of the symbol"),
            (&["0"], "put them back"),
            (&["drag"], "a border, to resize"),
        ],
    )],
    [
        section(
            "Divide the screen",
            Place::Window,
            &[
                (&["w"], "choose a window, w the next"),
                (&["←", "↑", "↓", "→"], "choose the one there"),
                (&["shift ←↑↓→"], "push it there"),
                (&["H", "J", "K", "L"], "the same"),
                (&["s"], "side by side, or below"),
                (&["<", ">"], "narrower, and wider"),
                (&["+", "-"], "taller, and shorter"),
            ],
        ),
        section(
            "Program",
            Place::Screen,
            &[
                (&["T"], "themes: the colors"),
                (&["o"], "open in the editor"),
                (&["e"], "go to the editor cursor"),
                (&["R"], "scan the project again"),
                (&["?"], "these keys: click to use one"),
                (&[":q", "ctrl c"], "quit"),
            ],
        ),
    ],
);

/// The keys that matter now, from the most useful: the last ones are left out if they do not
/// fit. What everybody tries first, such as the arrows, is only in the dialog.
#[must_use]
pub fn bar(app: &App) -> Keys {
    if app.help.is_some() {
        return &[(&["←", "→"], "other pages"), (&["esc"], "close")];
    }
    if let Some(picker) = &app.picker {
        if matches!(
            picker.rows.get(picker.selected),
            Some(ThemeRow::Group { .. })
        ) {
            return &[
                (&["↑", "↓"], "try"),
                (&["enter"], "open"),
                (&["/"], "find"),
                (&["tab"], "dark or light"),
                (&["esc"], "cancel"),
            ];
        }
        if picker.group.is_some() && picker.typing.is_none() {
            return &[
                (&["↑", "↓"], "try"),
                (&["enter"], "keep"),
                (&["/"], "find"),
                (&["tab"], "dark or light"),
                (&["esc"], "groups"),
            ];
        }
        return &[
            (&["↑", "↓"], "try"),
            (&["/"], "find"),
            (&["tab"], "dark or light"),
            (&["enter"], "keep"),
            (&["esc"], "cancel"),
        ];
    }
    if app.commit.is_some() {
        return &[
            (&["esc"], "close"),
            (&["]", "["], "file"),
            (&["enter"], "go to the file"),
            (&["O"], "site"),
        ];
    }
    if let Some(panel) = &app.panel {
        return match (&panel.typing, &panel.list, panel.tab) {
            (Some(_), ..) if panel.narrowed.is_some() => {
                &[(&["enter"], "keep the filter"), (&["esc"], "show all")]
            }
            (Some(_), ..) if panel.writing.is_some() => {
                &[(&["enter"], "go on"), (&["esc"], "give up")]
            }
            (Some(_), ..) => &[(&["enter"], "search"), (&["esc"], "cancel")],
            (None, _, Some(_)) if !panel.searches_commits() => &[
                (&["←", "→"], "views"),
                (&["enter"], "open"),
                (&["c"], "compare"),
                (&["/"], "filter"),
                (&["esc"], "close"),
            ],
            (None, Some(_), None) if !panel.searches_commits() => &[
                (&["enter"], "open"),
                (&["H"], "history"),
                (&["A"], "people"),
                (&["c"], "compare"),
                (&["/"], "filter"),
                (&["esc"], "back"),
            ],
            (None, _, Some(_)) => &[
                (&["←", "→"], "views"),
                (&["enter"], "open"),
                (&["c"], "compare"),
                (&["/"], "search commits"),
                (&["esc"], "close"),
            ],
            (None, Some(_), None) => &[
                (&["enter"], "open"),
                (&["H"], "history"),
                (&["A"], "people"),
                (&["c"], "compare"),
                (&["/"], "search commits"),
                (&["esc"], "back"),
            ],
            (None, None, None) if app.peek().is_some() => &[
                (&["]", "["], "change"),
                (&["space"], "mark as read"),
                (&["f"], "whole file"),
                (&["esc"], "back to the list"),
            ],
            (None, None, None) if panel.review.is_some() => &[
                (&["←", "→"], "tabs"),
                (&["enter"], "open"),
                (&["space"], "mark as read"),
                (&["o"], "order"),
                (&["esc"], "close"),
            ],
            (None, None, None) => &[(&["enter"], "go"), (&["esc"], "close")],
        };
    }
    if app.search.is_some() {
        return &[
            (&["↑", "↓"], "choose"),
            (&["enter"], "open"),
            (&["esc"], "cancel"),
        ];
    }
    if let Some(reader) = &app.reader {
        return if reader.typing.is_some() {
            &[(&["enter"], "go"), (&["esc"], "cancel")]
        } else {
            &[
                (&["esc"], "close"),
                (&["/"], "find"),
                (&[":"], "line or file"),
                (&["g d"], "declaration"),
                (&["shift tab"], "symbols"),
                (&["a"], "authors"),
                (&["c"], "commit"),
                (&["<", ">"], "versions"),
                (&["g h"], "history"),
            ]
        };
    }
    if app.windows.is_busy() {
        return &[
            (&["arrows"], "choose"),
            (&["shift arrows"], "push"),
            (&["s"], "turn"),
            (&["<", ">", "+", "-"], "resize"),
            (&["0"], "reset"),
            (&["esc"], "done"),
        ];
    }
    match app.screen {
        Screen::Loading if app.failure.is_some() => &[(&["R"], "try again"), (&[":q"], "quit")],
        Screen::Loading => &[(&[":q"], "quit")],
        Screen::Level { .. } if selection::is_graph(app) => &[
            (&["enter"], "go in"),
            (&["esc"], "go out"),
            (&["backspace"], "undo"),
            (&["f"], "rows"),
            (&["/"], "search"),
            (&["i"], "start"),
            (&["G"], "git"),
            (&[":q"], "quit"),
        ],
        Screen::Level { .. } => &[
            (&["←"], "who uses"),
            (&["→"], "uses"),
            (&["enter"], "go in"),
            (&["esc"], "go out"),
            (&["backspace"], "undo"),
            (&["/"], "search"),
            (&["i"], "start"),
            (&["G"], "git"),
            (&[":q"], "quit"),
        ],
        Screen::FileColumns { .. } => &[
            (&["enter"], "open"),
            (&["esc"], "back"),
            (&["v"], "code"),
            (&["H"], "history"),
            (&["A"], "people"),
            (&["G"], "git"),
        ],
        Screen::Contents { .. } | Screen::RelationColumns { .. } => &[
            (&["enter"], "links"),
            (&["esc"], "back"),
            (&["v"], "code"),
            (&["H"], "history of the symbol"),
            (&["G"], "git"),
        ],
    }
}
