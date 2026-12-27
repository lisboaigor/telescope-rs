//! What the screen shows, as data. Nothing here knows how it is drawn or how it changes: that is
//! [`crate::view`] and [`crate::app`].

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use ratatui::layout::Size;
use telescope_rs_core::git::{Blame, Entry, Hunk, Patch};
use telescope_rs_core::model::{
    FileId, FolderId, Language, Location, LspStatus, ModuleId, Outline, Project, Relations,
    SymbolRef,
};
use telescope_rs_core::query::Hit;
use telescope_rs_core::review::act::Act;
use telescope_rs_core::source::Source;
use telescope_rs_editor::Editor;

use crate::ask::{List, Request, Tab, Version};
use crate::board::Item;
use crate::layout::Zoom;
use crate::panel::{Panel, Part, Peek, Tone};
use crate::reviewed::{Reviewed, Seen};
use crate::theme::Theme;
use crate::trail::Trails;

pub mod dialogs;
pub mod windows;

use dialogs::{CommitView, Page, Reader, ThemePicker};
use windows::Windows;

/// How the review of the changes is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReviewView {
    /// The tab.
    pub part: Part,
    /// The files in the order of reading, not by risk.
    pub by_order: bool,
    /// The files that need no reading are listed.
    pub is_unfolded: bool,
}

/// Everything the screen shows.
#[derive(Debug, Clone, Default)]
pub struct App {
    /// The editor in use, if one was found.
    pub editor: Option<Editor>,
    /// Current project; `None` until the scan finishes.
    pub project: Option<Arc<Project>>,
    /// Current screen.
    pub screen: Screen,
    /// Previous screens, for `Esc`.
    pub history: Vec<Screen>,
    /// The search, if open.
    pub search: Option<Search>,
    /// Code dialog, if open.
    pub reader: Option<Reader>,
    /// List floating over the screen, if open.
    pub panel: Option<Panel>,
    /// Modules lit on the map: what a change reaches, or what the branch touches.
    pub lit: Option<Lit>,
    /// First end of the path being asked for.
    pub mark: Option<Hit>,
    /// Files the user marked, by the root of the project.
    pub trails: Trails,
    /// Changed files already read, by project.
    pub reviewed: Reviewed,
    /// How the review of the changes is shown.
    pub review: ReviewView,
    /// The changes under review, to show those of the file in focus beside the list.
    pub preview: Option<Arc<Patch>>,
    /// The last file asked for whole, to walk through it beside the list of the review.
    pub whole: Option<(PathBuf, Arc<Patch>)>,
    /// How the last thing sent to the pull request went, to stay on its review.
    pub acted: Option<(Tone, String)>,
    /// The file last read for the structure and the code dialog, or why it could not be read.
    pub source: Option<(PathBuf, Result<Arc<Source>, String>)>,
    /// Dialog with changes, if open. Over everything else.
    pub commit: Option<CommitView>,
    /// Who changed each line of the file on the screen, or why git does not say.
    pub blame: Option<(Version, Result<Arc<Blame>, String>)>,
    /// File git was asked about, for the authors of its lines.
    pub blaming: Option<Version>,
    /// Where a file is not as in the last commit.
    pub hunks: Option<(PathBuf, Vec<Hunk>)>,
    /// Commits of the file on the screen, to walk through its past.
    pub revisions: Option<(PathBuf, Arc<Vec<Entry>>)>,
    /// The authors are shown beside every line, and not only on the focused one.
    pub shows_blame: bool,
    /// The list that was asked for last, and the one it opens over.
    pub awaiting: Option<(List, Option<Box<Panel>>)>,
    /// Questions for git that have not left yet.
    pub asking: Vec<Request>,
    /// What to explore next, not yet handed out as an effect.
    pub opening: Option<Opening>,
    /// Which chain of looking again at the Actions is the current one.
    pub following: u64,
    /// Something was sent to a pull request and has no answer yet.
    pub is_sending: bool,
    /// Effects of what was typed, not yet handed out.
    pub pending: Vec<Effect>,
    /// What is explored is the copy of a pull request.
    pub is_copy: bool,
    /// Show the review when the project is ready.
    pub wants_review: bool,
    /// View of the git dialog that was open last.
    pub tab: Tab,
    /// Seconds since 1970, for how long ago things were.
    pub now: i64,
    /// Page of the keys dialog, if it is open.
    pub help: Option<Page>,
    /// Command being typed on the last row, after `:`. In the code dialog it is in
    /// [`Reader::typing`].
    pub command: Option<String>,
    /// Heat map on.
    pub heat: bool,
    /// Symbols already received.
    pub outlines: HashMap<FileId, Outline>,
    /// Links already received.
    pub relations: HashMap<SymbolRef, Relations>,
    /// Why the last request about a file failed.
    pub lsp_failures: HashMap<FileId, String>,
    /// State of the server of each language.
    pub lsp: HashMap<Language, LspStatus>,
    /// Line to focus in a file whose symbols have not arrived yet.
    pub jump: Option<(FileId, u32)>,
    /// Last lines of the activity panel.
    pub log: Vec<String>,
    /// Answer to the last key, when it changed nothing else on the screen.
    pub notice: Option<String>,
    /// The project on the screen is a draft: the content of its files is still being read.
    pub is_draft: bool,
    /// Files read by the current scan.
    pub files_read: usize,
    /// Why there is no project to show.
    pub failure: Option<String>,
    /// Heat map window, in days.
    pub churn_days: u32,
    /// The terminal has only 256 colors.
    pub few_colors: bool,
    /// Colors of the screen.
    pub theme: Theme,
    /// Name of the theme that was chosen. While the list is open, the colors may be of another.
    pub theme_name: String,
    /// List of themes, if open. Over everything but the keys.
    pub picker: Option<ThemePicker>,
    /// Groups of boxes that were opened on this graph, by their first item, and whether the user
    /// did it: `Esc` closes those.
    pub opened: BTreeMap<Item, bool>,
    /// Items of the group in focus, if it is on one: see [`crate::graph::group_in_focus`].
    pub group: Option<Vec<Item>>,
    /// How close the graph is seen.
    pub zoom: Zoom,
    /// Rows the user looked away from the focus of the graph.
    pub scroll: i32,
    /// Rows the user looked away from the focus of the structure.
    pub structure_scroll: i32,
    /// How the screen is divided among the graph and the windows.
    pub windows: Windows,
    /// Size of the terminal. The closest box above or below depends on it.
    pub size: Size,
}

impl App {
    /// Where the user is on the changes beside the list of the review, if the keys are there.
    #[must_use]
    pub fn peek(&self) -> Option<Peek> {
        self.panel.as_ref()?.review.as_ref()?.peek
    }
}

/// Modules lit on the map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lit {
    /// Why, for the title of the map.
    pub reason: String,
    /// How many files in each one.
    pub modules: BTreeMap<ModuleId, u32>,
    /// Weaker: how many files depend on those, in the modules that have none of them.
    pub reached: BTreeMap<ModuleId, u32>,
}

/// An open search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Search {
    /// What was typed.
    pub text: String,
    /// Position of the focused result.
    pub selected: usize,
}

/// How many results the search shows.
pub const SEARCH_RESULTS: usize = 8;

/// Where the user is. Each variant keeps only its own focus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Screen {
    /// Reading the project.
    #[default]
    Loading,
    /// Module map: the initial screen.
    Map {
        /// Focused module.
        module: ModuleId,
    },
    /// Inside a module.
    Module {
        /// Open module.
        module: ModuleId,
        /// Focused box.
        focus: Item,
    },
    /// Import graph centered on a file.
    Imports {
        /// File in the center.
        file: FileId,
        /// Focused box.
        focus: Item,
    },
    /// Graph of the subfolders and files of a folder.
    Folders {
        /// Open folder.
        folder: FolderId,
        /// Focused box: a part of the folder, or the folder itself.
        focus: Item,
    },
    /// Contents of a file.
    Contents {
        /// Focused symbol; index 0 is valid even without symbols.
        symbol: SymbolRef,
    },
    /// Folder in three columns.
    FileColumns {
        /// File in the middle column.
        file: FileId,
        /// Focused column and row.
        focus: ColumnFocus,
    },
    /// Links of a symbol in three columns.
    RelationColumns {
        /// Symbol in the middle column.
        symbol: SymbolRef,
        /// Focused column and row.
        focus: ColumnFocus,
    },
}

/// Focus on the three-column screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnFocus {
    /// Left column, on this row.
    Left(usize),
    /// Middle column.
    Middle,
    /// Right column, on this row.
    Right(usize),
}

/// What can be explored in the place of the current folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// A copy with this pull request checked out.
    Pull(u64),
    /// The project the program was opened on.
    Home,
}

/// Effect that [`crate::app::update`] asks for and the main loop runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Request the symbols.
    RequestOutline(FileId),
    /// Request the links.
    RequestRelations(SymbolRef),
    /// Read a file for the structure or the code dialog. The answer comes back through [`crate::app::receive_source`].
    ReadSource(PathBuf),
    /// Look for the declaration of a name in these files. The answer comes back through
    /// [`crate::app::receive_declarations`].
    FindDeclaration {
        /// The name.
        name: String,
        /// Files, absolute.
        paths: Vec<PathBuf>,
    },
    /// Ask git something. The answer comes back through [`crate::app::git::receive`].
    AskGit(Request),
    /// Open an address in the browser.
    OpenLink(String),
    /// Keep the changed files already read of a project.
    SaveReviewed {
        /// Root of the project.
        root: PathBuf,
        /// All of them.
        seen: Seen,
    },
    /// Call [`crate::app::git::follow`] with this number after a while.
    Follow(u64),
    /// Ask how the pull request at this address stands. The answer comes back through
    /// [`crate::app::pull::standing`].
    PullStanding(String),
    /// Change a pull request, as confirmed. The answer comes back through
    /// [`crate::app::pull::sent`].
    ActOnPull {
        /// Address of the pull request.
        url: String,
        /// Commit that was read.
        head: String,
        /// What to do.
        act: Act,
    },
    /// Explore another folder in the place of this one.
    Open(Opening),
    /// Keep the marked files of a project.
    SaveTrail {
        /// Root of the project.
        root: PathBuf,
        /// All of its marked files.
        marks: Vec<PathBuf>,
    },
    /// Read the themes. The answer comes back through [`crate::app::themes::receive`].
    ReadThemes,
    /// Keep the name of the chosen theme.
    SaveTheme(String),
    /// Scan again.
    Rescan,
    /// Open in the editor.
    OpenInEditor(Location),
    /// Ask the editor for the cursor.
    AskCursor,
    /// Quit.
    Quit,
}
