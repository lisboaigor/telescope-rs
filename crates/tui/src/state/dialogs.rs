//! The dialogs that may be open: the code of a file, the changes of a commit, the themes and the
//! keys.

use std::path::PathBuf;
use std::sync::Arc;

use telescope_rs_core::git::Patch;
use telescope_rs_core::model::{Commit, FileId};
use telescope_rs_core::source::Source;

use crate::ask::{Shown, Version};
use crate::motion::Find;
use crate::theme::Theme;
use crate::theme::file::Entry;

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

/// The open list of themes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemePicker {
    /// All of them, by name.
    pub all: Vec<Entry>,
    /// The ones with what was typed in their names.
    pub entries: Vec<Entry>,
    /// Part of a name, while it is being typed.
    pub typing: Option<String>,
    /// Focused one.
    pub selected: usize,
    /// Colors to go back to.
    pub before: Theme,
}

impl ThemePicker {
    /// Leaves only the themes with `typing` in their names. The focus stays on its theme, or goes
    /// to the first one that can be used.
    pub fn search(&mut self, typing: Option<String>) {
        let plain = |text: &str| text.to_lowercase().replace([' ', '_'], "-");
        let part = plain(typing.as_deref().unwrap_or_default());
        let focus = self.entries.get(self.selected);
        let focus = focus.map(|entry| entry.name.clone());
        let found = self.all.iter();
        let found = found.filter(|entry| plain(&entry.name).contains(&part));
        self.entries = found.cloned().collect();
        let entries = || self.entries.iter();
        let own = entries().position(|entry| Some(&entry.name) == focus.as_ref());
        let own = own.or_else(|| entries().position(|entry| entry.theme.is_ok()));
        self.selected = own.unwrap_or(0);
        self.typing = typing;
    }

    /// Moves the focus this many rows, stopping at the ends. Never stops on a theme that cannot
    /// be used.
    pub fn walk(&mut self, rows: isize) {
        let usable: Vec<usize> = (0..self.entries.len())
            .filter(|&index| self.entries[index].theme.is_ok())
            .collect();
        let own = usable.partition_point(|&index| index < self.selected);
        let last = usable.len().saturating_sub(1);
        if let Some(&index) = usable.get(own.saturating_add_signed(rows).min(last)) {
            self.selected = index;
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
