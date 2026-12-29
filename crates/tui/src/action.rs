//! What the user can ask for. The keys of each action are in `docs/screens.md`.

use ratatui::layout::Position;

use crate::motion::Motion;

/// What only the code dialog does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Walk {
    /// A digit of a count, or the first key of two.
    Await(char),
    /// Forget the keys that waited for another one.
    Cancel,
    /// Move the cursor.
    Go(Motion),
    /// Look for the last letter again: in the same direction (`true`) or in the other one.
    Again(bool),
    /// To a line of the screen.
    Screen(Spot),
    /// Scroll until the line of the cursor is there.
    Align(Spot),
    /// Half a page down (`true`) or up.
    HalfPage(bool),
    /// Next (`true`) or previous place with the word under the cursor.
    Word(bool),
    /// Where the word under the cursor is declared.
    Declaration,
    /// Next (`true`) or previous line that is not as in the last commit.
    Change(bool),
    /// Back (`false`) to where the cursor was before a jump, and forward again.
    Jump(bool),
    /// Start typing a command. It works everywhere.
    Command,
}

/// A part of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// First line.
    Top,
    /// The one in the middle.
    Middle,
    /// Last line.
    Bottom,
}

/// What only the window of the review does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InReview {
    /// The tab of this number, from 1.
    Tab(usize),
    /// The next (`true`) or previous tab.
    Beside(bool),
    /// By risk, or in the order of reading.
    Order,
    /// The whole file beside the list, or only what changed.
    Whole,
    /// The button of this key.
    Button(char),
}

/// A request, without the key that caused it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Something of the review.
    Review(InReview),
    /// Move the focus.
    Move(Direction),
    /// Open, center or go to the focused item.
    Enter,
    /// Go out of what is open.
    Back,
    /// Come back from the last step.
    Undo,
    /// Show every file that imports the file, and that it imports.
    ShowImports,
    /// Show the file among what is beside it.
    ShowPlace,
    /// Show the contents of the file.
    ShowContents,
    /// Show the links of the symbol in three columns.
    ShowRelations,
    /// Next (`true`) or previous file in the folder.
    CycleFile(bool),
    /// Next (`true`) or previous folder in the module.
    CycleFolder(bool),
    /// Next (`true`) or previous module.
    CycleModule(bool),
    /// Open in the editor.
    OpenInEditor,
    /// Go to where the editor cursor is.
    FollowEditor,
    /// Turn the heat map on or off.
    ToggleHeat,
    /// Switch the folders and files between rows and a graph.
    ToggleGraph,
    /// Scan the project again.
    Rescan,
    /// Start searching.
    StartSearch,
    /// List the files to start reading by.
    ShowReading,
    /// Show how far a change in the focused item reaches.
    ShowImpact,
    /// Mark one end of a path; the second time, show the path.
    MarkPath,
    /// Explain the cycle of the focused module.
    ShowCycle,
    /// Show what the current branch changes.
    ShowDiff,
    /// Mark the focused file of the review as read, or not.
    ToggleSeen,
    /// List files that change together without importing each other.
    ShowCoupling,
    /// List the external libraries.
    ShowLibraries,
    /// List the files nobody imports.
    ShowLoose,
    /// Mark or unmark the file in the trail.
    ToggleTrail,
    /// List the trail.
    ShowTrail,
    /// List the commits that touched the focused item.
    ShowHistory,
    /// List the people who made commits on the focused item.
    ShowPeople,
    /// Open the git dialog: graph, branches, stashes and the rest.
    OpenGit,
    /// Compare the current branch with the focused row of a git list.
    Compare,
    /// List the commits that touched the focused line of code.
    ShowLineHistory,
    /// Show what changed in the version of the file in the code dialog.
    ShowChanges,
    /// An older (`true`) or newer version of the file in the code dialog.
    WalkRevisions(bool),
    /// Open the focused file or commit on the site of the repository.
    OpenLink,
    /// Show what the commit of the focused line of code changed.
    ShowCommit,
    /// Show or hide who changed each line of code.
    ToggleBlame,
    /// Walk through the code dialog.
    Walk(Walk),
    /// Open or close the code dialog.
    OpenReader,
    /// Look a little down (`true`) or up the graph, without moving the focus.
    Scroll(bool),
    /// The wheel of the mouse, down (`true`) or up, with the pointer here.
    Wheel(Position, bool),
    /// A page down (`true`) or up, in the code or the graph.
    Page(bool),
    /// To the end (`true`) or the beginning of the code or the graph.
    Edge(bool),
    /// From the code to the symbols and back.
    SwitchPane,
    /// Next (`true`) or previous symbol in the code.
    NextSymbol(bool),
    /// Next (`true`) or previous place with the text to find.
    FindNext(bool),
    /// Open or close the list of themes.
    ShowThemes,
    /// Show or hide the list of keys.
    ToggleHelp,
    /// Show or hide a window.
    ToggleWindow(Window),
    /// Choose a window, or the next one, or the graph.
    ChooseWindow,
    /// Push the chosen tile to another place.
    PushWindow(Direction),
    /// Put the chosen tile and the next one side by side, or one below the other.
    TurnWindow,
    /// Make the chosen tile wider (right), narrower (left), taller (down) or shorter (up).
    ResizeWindow(Direction),
    /// Put the windows back in their places.
    ResetWindows,
    /// A click of the mouse, with the pointer here.
    Click(Position),
    /// The pointer moved here with the button down.
    Drag(Position),
    /// The button is up again.
    Release,
    /// Letter typed in the search.
    SearchInput(char),
    /// Erase the last letter of the search.
    SearchErase,
    /// Say how to quit.
    HowToQuit,
    /// Quit.
    Quit,
}

/// Direction of the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Up.
    Up,
    /// Down.
    Down,
    /// Left.
    Left,
    /// Right.
    Right,
}

/// A window. Its number is the key that shows or hides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// What is known about the focused item.
    Details,
    /// Messages of the servers behind the program.
    Activity,
    /// What the focused file declares or, among its symbols, the code of the focused one.
    Structure,
    /// Files of the folder, on the screens of a file.
    Folder,
}

impl Window {
    /// Its key.
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Self::Details => 1,
            Self::Activity => 2,
            Self::Folder => 3,
            Self::Structure => 4,
        }
    }

    /// Whether it uses all the height it can get, instead of what its content needs.
    #[must_use]
    pub const fn fills(self) -> bool {
        matches!(self, Self::Structure | Self::Folder)
    }
}
