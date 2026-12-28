//! Lists that float over the screen: each row says something and may lead somewhere.

use std::path::PathBuf;

use telescope_rs_core::query::Hit;
use telescope_rs_core::review::act::{Act, Method, Verdict};

use crate::action::Direction;
use crate::ask::{List, Shown, Tab};
use crate::commit_graph::Cell;

/// A step of acting on the pull request under review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullStep {
    /// Type the message of a review.
    Write(Verdict),
    /// See how it stands, to merge it.
    Merge,
    /// Type its number, to merge it this way.
    Confirm(Method),
    /// It was confirmed.
    Send(Act),
    /// Give up.
    Back,
}

/// A way of looking at the review that a row changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    /// By risk, or in the order of reading.
    Order,
    /// The files that need no reading, shown or folded.
    Skipped,
}

/// A part of the review, one tab each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Part {
    /// All of it in one screen: what may go wrong, what to read with care, what to skip.
    #[default]
    Summary,
    /// What there is to read.
    Files,
    /// The public declarations that changed.
    Api,
    /// What changed between files and modules.
    Structure,
    /// What the pull request and its reviewers say.
    Talk,
}

impl Part {
    /// On its tab.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Summary => "Summary",
            Self::Files => "Files",
            Self::Api => "API",
            Self::Structure => "Structure",
            Self::Talk => "Talk",
        }
    }
}

/// An action of the reviewer: a key, and a place to click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// The key.
    pub key: char,
    /// What it does.
    pub label: &'static str,
    /// Its color.
    pub tone: Tone,
    /// Where it leads.
    pub target: Target,
}

/// The keys are on the changes beside the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peek {
    /// The focused row of them.
    pub line: usize,
    /// The whole file, not only what changed.
    pub whole: bool,
}

/// What the window of the review has around its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// How things stand, below the summary.
    pub head: Vec<Vec<Span>>,
    /// What can be done with the pull request.
    pub buttons: Vec<Button>,
    /// The tabs there are, each with how much it has.
    pub tabs: Vec<(Part, usize)>,
    /// The tab the rows are of.
    pub part: Part,
    /// Where the user is in the changes beside the list, if the keys are there.
    pub peek: Option<Peek>,
}

/// What a row of the review says beside itself, where there is room.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    /// The row in few words: its name and what stands out.
    pub short: String,
    /// On the right of the short row.
    pub mark: Detail,
    /// Why to look at it.
    pub why: Vec<Span>,
    /// The line of the file it is about.
    pub line: Option<u32>,
}

/// What is being typed about a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writing {
    /// The message of a review.
    Message(Verdict),
    /// Its number, which confirms a merge.
    Number(Method),
}

/// Where a row leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Changes how the review is shown.
    Review(Toggle),
    /// The row can be walked to, to scroll, and leads nowhere.
    Nowhere,
    /// Act on the pull request under review.
    Act(PullStep),
    /// A module, folder or file.
    Place(Hit),
    /// Changes, and the file or folder to start at, relative to the root.
    Patch(Shown, PathBuf),
    /// The description and the comments of the pull request.
    Pull,
    /// A pull request to review, by its number.
    PullRequest(u64),
    /// Back from the copy of a pull request to the project.
    Home,
    /// Another list, over this one.
    List(List),
}

impl From<Hit> for Target {
    fn from(hit: Hit) -> Self {
        Self::Place(hit)
    }
}

/// What a piece of text is, which gives it its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Nothing of its own.
    Plain,
    /// The name of someone, who keeps one color everywhere.
    Person,
    /// Added lines and files, and commits that are ahead.
    Added,
    /// Removed lines and files, and commits that are behind.
    Removed,
    /// What asks for attention: not committed, a draft, a renamed file.
    Warning,
    /// The branch in use.
    Head,
    /// A branch.
    Branch,
    /// A branch of another repository.
    Remote,
    /// A tag.
    Tag,
    /// A badge on a solid color: approved, passed, approve.
    Approved,
    /// The same: changes requested, failed, conflicts.
    Refused,
    /// The same: waiting, a draft, not reviewed yet.
    Pending,
    /// The same: an action that decides nothing.
    Neutral,
    /// The same: merged, to merge.
    Merged,
}

impl Tone {
    /// Drawn as a badge, with the color behind the text.
    #[must_use]
    pub const fn is_badge(self) -> bool {
        matches!(
            self,
            Self::Approved | Self::Refused | Self::Pending | Self::Neutral | Self::Merged
        )
    }
}

/// A piece of text of one tone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// The text.
    pub text: String,
    /// What it is.
    pub tone: Tone,
}

impl Span {
    /// A piece of that tone.
    #[must_use]
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}

/// What is on the right of a row, in pieces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detail(pub Vec<Span>);

impl Detail {
    /// The pieces that say something, with ` · ` between them.
    #[must_use]
    pub fn joined(spans: impl IntoIterator<Item = Span>) -> Self {
        let mut joined = Vec::new();
        for span in spans.into_iter().filter(|span| !span.text.is_empty()) {
            if !joined.is_empty() {
                joined.push(Span::new(" · ", Tone::Plain));
            }
            joined.push(span);
        }
        Self(joined)
    }
}

impl From<String> for Detail {
    fn from(text: String) -> Self {
        Self::joined([Span::new(text, Tone::Plain)])
    }
}

impl From<&str> for Detail {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

/// A row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// On the left.
    pub text: String,
    /// On the right: the reason, or how much.
    pub detail: Detail,
    /// Where `Enter` goes. Without it, the row is a heading and never has the focus.
    pub target: Option<Target>,
    /// Lines of the graph of commits, before the text.
    pub lead: Vec<Cell>,
    /// Names of branches and tags, before the text.
    pub marks: Vec<Span>,
    /// Of the review: what is shown beside it.
    pub about: Option<Box<About>>,
}

impl Row {
    /// A row that leads nowhere.
    #[must_use]
    pub fn heading(text: impl Into<String>, detail: impl Into<Detail>) -> Self {
        Self {
            text: text.into(),
            detail: detail.into(),
            target: None,
            lead: Vec::new(),
            marks: Vec::new(),
            about: None,
        }
    }
}

/// A list of which only some rows are shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narrowed {
    /// What the rows shown have.
    pub text: String,
    /// All of them.
    pub all: Vec<Row>,
}

impl Row {
    /// Whether it says every word of `words`, which are in small letters.
    fn says(&self, words: &[String]) -> bool {
        let details = self.detail.0.iter().chain(&self.marks);
        let mut said = self.text.to_lowercase();
        for span in details {
            said.push(' ');
            said.push_str(&span.text.to_lowercase());
        }
        words.iter().all(|word| said.contains(word.as_str()))
    }
}

/// An open list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    /// On the border.
    pub title: String,
    /// Below the title: what the whole list says.
    pub summary: String,
    /// Rows.
    pub rows: Vec<Row>,
    /// Focused row.
    pub selected: usize,
    /// View of the git dialog, if it is that dialog.
    pub tab: Option<Tab>,
    /// What git was asked for, if the rows come from it.
    pub list: Option<List>,
    /// The list `Esc` goes back to.
    pub below: Option<Box<Panel>>,
    /// Text to search commits by, while it is being typed.
    pub typing: Option<String>,
    /// Only the rows that say what was typed are shown.
    pub narrowed: Option<Narrowed>,
    /// Something in it is still running, and it is asked again from time to time.
    pub is_live: bool,
    /// What is typed is about a pull request.
    pub writing: Option<Writing>,
    /// It waits to know how a pull request stands.
    pub awaits_standing: bool,
    /// It is the review of the changes, where files are marked as seen.
    pub review: Option<Box<Frame>>,
}

impl Panel {
    /// List with the focus on the first row that leads somewhere.
    #[must_use]
    pub fn new(title: impl Into<String>, summary: impl Into<String>, rows: Vec<Row>) -> Self {
        let selected = rows
            .iter()
            .position(|row| row.target.is_some())
            .unwrap_or(0);
        Self {
            title: title.into(),
            summary: summary.into(),
            rows,
            selected,
            tab: None,
            list: None,
            below: None,
            typing: None,
            writing: None,
            is_live: false,
            narrowed: None,
            awaits_standing: false,
            review: None,
        }
    }

    /// Whether `/` asks git for commits, in the whole history, rather than looking in the rows.
    #[must_use]
    pub const fn searches_commits(&self) -> bool {
        matches!(self.list, Some(List::Graph | List::Commits(_)))
    }

    /// Shows only the rows that say every word of `text`, whatever the case of the letters.
    pub fn narrow(&mut self, text: &str) {
        let all = match self.narrowed.take() {
            Some(narrowed) => narrowed.all,
            None => std::mem::take(&mut self.rows),
        };
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        // The way back to the project is not one of the things listed.
        let is_shown = |row: &&Row| row.target == Some(Target::Home) || row.says(&words);
        self.rows = all.iter().filter(is_shown).cloned().collect();
        let first = self.rows.iter().position(|row| row.target.is_some());
        self.selected = first.unwrap_or(0);
        self.narrowed = Some(Narrowed {
            text: text.to_owned(),
            all,
        });
    }

    /// Shows all the rows again, with the focus where it was.
    pub fn widen(&mut self) {
        let Some(narrowed) = self.narrowed.take() else {
            return;
        };
        let focused = self.rows.get(self.selected);
        let place = focused.and_then(|row| narrowed.all.iter().position(|other| other == row));
        self.selected = place.unwrap_or(0);
        self.rows = narrowed.all;
    }

    /// Where the focused row leads.
    #[must_use]
    pub fn target(&self) -> Option<&Target> {
        self.rows.get(self.selected)?.target.as_ref()
    }

    /// Moves the focus, skipping headings.
    pub fn walk(&mut self, direction: Direction) {
        let leads = |&index: &usize| self.rows[index].target.is_some();
        let next = match direction {
            Direction::Up => (0..self.selected.min(self.rows.len())).rev().find(leads),
            Direction::Down => (self.selected + 1..self.rows.len()).find(leads),
            Direction::Left | Direction::Right => None,
        };
        self.selected = next.unwrap_or(self.selected);
    }
}
