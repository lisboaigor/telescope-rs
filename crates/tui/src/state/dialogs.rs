//! The dialogs that may be open: the code of a file, the changes of a commit, the themes and the
//! keys.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use telescope_rs_core::git::Patch;
use telescope_rs_core::model::{Commit, FileId};
use telescope_rs_core::source::Source;

use crate::ask::{Shown, Version};
use crate::motion::Find;
use crate::theme::file::Entry;
use crate::theme::{Theme, family};

/// The open dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reader {
    /// File shown, absolute.
    pub path: PathBuf,
    /// The same file, if it is in the project.
    pub file: Option<FileId>,
    /// Line of the cursor, from 0.
    pub line: usize,
    /// Character of the line the cursor is on, from 0.
    pub column: usize,
    /// The one it goes back to when the lines are long enough.
    pub wanted: usize,
    /// First line on the screen. `None` puts the cursor in the middle.
    pub top: Option<usize>,
    /// Columns hidden on the left.
    pub left: u16,
    /// The arrows walk through the symbols instead of the lines.
    pub in_symbols: bool,
    /// Text to find. Empty if there is none.
    pub find: String,
    /// Only whole words are the text to find.
    pub is_word: bool,
    /// What is being typed, if anything is.
    pub typing: Option<Typing>,
    /// Keys that wait for another one.
    pub pending: Pending,
    /// Last letter looked for in a line.
    pub letter: Option<Find>,
    /// Name whose declaration is being looked for in other files.
    pub asked: Option<String>,
    /// Where the cursor was before each jump.
    pub jumps: Vec<Jump>,
    /// Where it is among them. At the end, unless it went back.
    pub jump: usize,
    /// An old version of the file, instead of the one on the disk.
    pub past: Option<Past>,
}

/// Text typed on the last row of the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typing {
    /// Text to find, kept in [`Reader::find`].
    Find,
    /// A command, after `:`.
    Command(String),
}

/// Keys of the code dialog that wait for another one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pending {
    /// How many times, or which line.
    pub count: Option<usize>,
    /// First key of two.
    pub prefix: Option<char>,
}

/// A place in the code to come back to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jump {
    /// File, absolute.
    pub path: PathBuf,
    /// Line, from 0.
    pub line: usize,
    /// Character, from 0.
    pub column: usize,
}

/// An old version of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Past {
    /// Which one, from 0 for the newest.
    pub index: usize,
    /// How many there are.
    pub count: usize,
    /// Commit that made it.
    pub commit: Commit,
    /// The same, with the path the file had.
    pub version: Version,
    /// The text, once it arrives, or why it cannot be read.
    pub source: Option<Result<Arc<Source>, String>>,
}

/// The open dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitView {
    /// What it shows.
    pub shown: Shown,
    /// File or folder it was opened from, relative to the root.
    pub about: PathBuf,
    /// The changes, once they arrive.
    pub patch: Option<Result<Arc<Patch>, String>>,
    /// Focused row, among the message and the changes.
    pub line: usize,
    /// Of a review, all the changes: `patch` has what was read folded.
    pub full: Option<Arc<Patch>>,
}

/// Which themes the list has: it never goes from one kind to the other by walking, which would
/// flash the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// With a dark background.
    Dark,
    /// With a light one.
    Light,
}

impl Tone {
    /// Both, in the order of their tabs.
    pub const ALL: [Self; 2] = [Self::Dark, Self::Light];

    /// What its tab says.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    /// The kind of these colors.
    #[must_use]
    pub fn of(theme: &Theme) -> Self {
        if theme.is_light() {
            Self::Light
        } else {
            Self::Dark
        }
    }
}

/// A row of the list of themes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeRow {
    /// Themes that belong together, to be opened.
    Group {
        /// Name of the group.
        name: String,
        /// Its themes, by their places in [`ThemePicker::all`].
        of: Vec<usize>,
    },
    /// A theme, by its place in [`ThemePicker::all`].
    Theme(usize),
}

/// The open list of themes: first the groups, then the themes of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemePicker {
    /// All of them, by name.
    pub all: Vec<Entry>,
    /// Which of them are listed.
    pub tone: Tone,
    /// The rows of the list.
    pub rows: Vec<ThemeRow>,
    /// Group that is open.
    pub group: Option<String>,
    /// Part of a name, while it is being typed. It is looked for in every group.
    pub typing: Option<String>,
    /// Focused row.
    pub selected: usize,
    /// Colors to go back to.
    pub before: Theme,
}

impl ThemePicker {
    /// The list with the groups of the kind of the theme called `current`, on its group.
    #[must_use]
    pub fn new(all: Vec<Entry>, current: &str, before: Theme) -> Self {
        let own = all.iter().find(|entry| entry.name == current);
        let own = own.and_then(|entry| entry.theme.as_ref().ok());
        let tone = Tone::of(own.unwrap_or(&before));
        let mut picker = Self {
            all,
            tone,
            rows: Vec::new(),
            group: None,
            typing: None,
            selected: 0,
            before,
        };
        picker.fill(current);
        picker
    }

    /// The theme that a row shows: itself or, of a group, `current` if it is there.
    #[must_use]
    pub fn entry(&self, row: usize, current: &str) -> Option<&Entry> {
        match self.rows.get(row)? {
            ThemeRow::Theme(index) => self.all.get(*index),
            ThemeRow::Group { of, .. } => {
                let of = || of.iter().filter_map(|&index| self.all.get(index));
                of().find(|entry| entry.name == current)
                    .or_else(|| of().find(|entry| entry.theme.is_ok()))
                    .or_else(|| of().next())
            }
        }
    }

    /// The row in focus can be kept or opened.
    #[must_use]
    pub fn is_usable(&self, row: usize) -> bool {
        match self.rows.get(row) {
            Some(ThemeRow::Theme(index)) => self.all[*index].theme.is_ok(),
            Some(ThemeRow::Group { of, .. }) => {
                of.iter().any(|&index| self.all[index].theme.is_ok())
            }
            None => false,
        }
    }

    /// Opens the group in focus, on the theme called `current` if it is there. Does nothing on a
    /// theme.
    pub fn open(&mut self, current: &str) {
        let Some(ThemeRow::Group { name, .. }) = self.rows.get(self.selected) else {
            return;
        };
        self.group = Some(name.clone());
        self.typing = None;
        self.fill(current);
    }

    /// Goes back to the groups, on the one that was open.
    pub fn close(&mut self) {
        let Some(open) = self.group.take() else {
            return;
        };
        self.typing = None;
        self.rows = self.rows_of("");
        let is_open = |row: &ThemeRow| matches!(row, ThemeRow::Group { name, .. } if *name == open);
        self.selected = self.rows.iter().position(is_open).unwrap_or(0);
    }

    /// Leaves only the themes with `typing` in their names, of every group. Without a text, the
    /// rows are those of before. The focus stays on its theme, or goes to the first one.
    pub fn search(&mut self, typing: Option<String>, current: &str) {
        let focus = self.entry(self.selected, current);
        let focus = focus.map_or_else(|| current.to_owned(), |entry| entry.name.clone());
        self.typing = typing;
        self.fill(&focus);
    }

    /// Lists the themes of a kind, in the group of the one in focus if it has more than one there.
    pub fn show(&mut self, tone: Tone, current: &str) {
        if tone == self.tone {
            return;
        }
        let focus = self.entry(self.selected, current);
        let family = focus.map(|entry| family::of(&entry.name).to_owned());
        self.tone = tone;
        let family = family.unwrap_or_default();
        let members = self.all.iter().filter(|entry| self.has(entry));
        if members
            .filter(|entry| family::of(&entry.name) == family)
            .count()
            < 2
        {
            self.group = None;
        }
        self.fill(current);
        let is_of_family = |row: &ThemeRow| match row {
            ThemeRow::Theme(index) => family::of(&self.all[*index].name) == family,
            ThemeRow::Group { name, .. } => *name == family,
        };
        // Inside of the group they are all of the family: the focus is where `fill` left it.
        if self.group.is_none()
            && let Some(row) = self.rows.iter().position(is_of_family)
        {
            self.selected = row;
        }
    }

    /// The theme is of the kind that is listed. One that cannot be used is in both.
    #[must_use]
    pub fn has(&self, entry: &Entry) -> bool {
        entry
            .theme
            .as_ref()
            .map_or(true, |theme| Tone::of(theme) == self.tone)
    }

    /// Makes the rows, and puts the focus on the theme called `focus`, or on the first that can be
    /// used.
    fn fill(&mut self, focus: &str) {
        let typed = self.typing.clone().unwrap_or_default();
        self.rows = self.rows_of(&typed);
        let has_focus = |row: &ThemeRow| match row {
            ThemeRow::Theme(index) => self.all[*index].name == focus,
            ThemeRow::Group { of, .. } => of.iter().any(|&index| self.all[index].name == focus),
        };
        let own = self.rows.iter().position(has_focus);
        let own = own.filter(|&row| self.is_usable(row));
        let first = || (0..self.rows.len()).find(|&row| self.is_usable(row));
        self.selected = own.or_else(first).unwrap_or(0);
    }

    fn rows_of(&self, typed: &str) -> Vec<ThemeRow> {
        let plain = |text: &str| text.to_lowercase().replace([' ', '_'], "-");
        let part = plain(typed);
        let all = self.all.iter().enumerate();
        let all = all.filter(|(_, entry)| self.has(entry));
        if !part.is_empty() {
            let found = all.filter(|(_, entry)| plain(&entry.name).contains(&part));
            return found.map(|(index, _)| ThemeRow::Theme(index)).collect();
        }
        if let Some(group) = &self.group {
            let own = all.filter(|(_, entry)| family::of(&entry.name) == group);
            return own.map(|(index, _)| ThemeRow::Theme(index)).collect();
        }
        let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (index, entry) in all {
            groups
                .entry(family::of(&entry.name))
                .or_default()
                .push(index);
        }
        let rows = groups.into_iter().map(|(name, of)| match of[..] {
            // Alone, it is chosen at once.
            [only] => ThemeRow::Theme(only),
            _ => ThemeRow::Group {
                name: name.to_owned(),
                of,
            },
        });
        rows.collect()
    }

    /// Moves the focus this many rows, stopping at the ends. Never stops on a theme that cannot
    /// be used.
    pub fn walk(&mut self, rows: isize) {
        let usable: Vec<usize> = (0..self.rows.len())
            .filter(|&row| self.is_usable(row))
            .collect();
        let own = usable.partition_point(|&row| row < self.selected);
        let last = usable.len().saturating_sub(1);
        if let Some(&row) = usable.get(own.saturating_add_signed(rows).min(last)) {
            self.selected = row;
        }
    }
}

/// Pages of the dialog, in the order of its tabs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    /// Walking through the project.
    #[default]
    Explore,
    /// Questions about the project.
    Questions,
    /// Walking through the code dialog.
    Code,
    /// Who changed the code in the dialog, and when.
    Lines,
    /// History, branches and changes.
    Git,
    /// Windows and the program.
    Windows,
}

impl Page {
    /// All of them, in order.
    pub const ALL: [Self; 6] = [
        Self::Explore,
        Self::Questions,
        Self::Code,
        Self::Lines,
        Self::Git,
        Self::Windows,
    ];

    /// The one after or before, going around.
    #[must_use]
    pub fn beside(self, forward: bool) -> Self {
        let count = Self::ALL.len();
        let own = Self::ALL.iter().position(|page| *page == self);
        Self::ALL[(own.unwrap_or(0) + if forward { 1 } else { count - 1 }) % count]
    }

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Explore => "Explore",
            Self::Questions => "Questions",
            Self::Code => "Code",
            Self::Lines => "Authors",
            Self::Git => "Git",
            Self::Windows => "Windows",
        }
    }
}
