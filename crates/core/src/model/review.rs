//! What a change does to the structure of the project, for whoever reviews it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{FileId, ModuleId};

/// How much care a changed file asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Risk {
    /// The file.
    pub file: FileId,
    /// More is riskier. Only good to compare files of one change.
    pub score: u32,
    /// What it comes from.
    pub reasons: Vec<String>,
}

/// What the changes of a [`Diff`](crate::model::Diff) bring, compared to the project as it was
/// in the base.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    /// Commit where the branch left the base.
    pub since: String,
    /// Changed files that are not committed, in path order.
    pub uncommitted: Vec<FileId>,
    /// Imports that did not exist: who imports, and what.
    pub added_imports: Vec<(FileId, FileId)>,
    /// Imports that are gone. The files may be gone too.
    pub removed_imports: Vec<(PathBuf, PathBuf)>,
    /// Cycles between files that did not exist, or that got bigger.
    pub new_cycles: Vec<Vec<FileId>>,
    /// Modules that did not depend on the other one.
    pub new_module_links: Vec<(ModuleId, ModuleId)>,
    /// Imports that break a rule of the project and did not before.
    pub new_violations: Vec<NewViolation>,
    /// External libraries that nothing used.
    pub new_libraries: Vec<(FileId, String)>,
    /// Changed files with functions, without tests of their own.
    pub untested: Vec<FileId>,
    /// Stretches of new code that are also somewhere else.
    pub duplicates: Vec<Duplicate>,
    /// The changed files, in the order to read them: what is used before who uses it.
    pub steps: Vec<Step>,
    /// The pull request, if one was asked for.
    pub pull: Option<Pull>,
    /// The stamps of the stretches of each changed file: what is read of them.
    pub parts: BTreeMap<PathBuf, Vec<u64>>,
    /// New lines of code in the files that ask to be read.
    pub added_lines: u32,
    /// The same, of each file.
    pub added_by_file: BTreeMap<PathBuf, u32>,
    /// Lines added and removed in each changed file, of any kind.
    pub lines_by_file: BTreeMap<PathBuf, (u32, u32)>,
    /// Files that need no reading, and why.
    pub skipped: Vec<(PathBuf, Skip)>,
    /// Of `steps`, the files that need no reading.
    pub skipped_files: Vec<FileId>,
    /// The files of `steps`, the ones that ask for more care first.
    pub risks: Vec<Risk>,
    /// What may go wrong, the most serious first.
    pub signals: Vec<Signal>,
    /// Public declarations that changed, with who names them.
    pub api: Vec<ApiChange>,
    /// New lines that no test ran, when the project has a report.
    pub coverage: Option<Coverage>,
    /// The commits of the branch, and how many an assistant co-wrote.
    pub assisted: Assisted,
}

/// A file to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The file.
    pub file: FileId,
    /// Of its content: it changes when the file does, and what was seen is no longer seen.
    pub stamp: u64,
}

/// An import that a rule forbids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewViolation {
    /// Who imports.
    pub from: FileId,
    /// What it imports.
    pub to: FileId,
    /// Why it is forbidden, if the rule says.
    pub because: Option<String>,
}

/// The same code in two places.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Duplicate {
    /// Where the new code is.
    pub file: FileId,
    /// Its first line, from 1.
    pub line: u32,
    /// Where it also is.
    pub other: FileId,
    /// Its first line there.
    pub other_line: u32,
    /// How many lines of code are equal, without counting the blank ones and comments.
    pub lines: u32,
    /// The new function that is all of it, or almost, a copy.
    pub function: Option<String>,
}

/// A pull request of GitHub.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pull {
    /// Its number.
    pub number: u64,
    /// Title.
    pub title: String,
    /// Address of its page.
    pub url: String,
    /// Its last commit when it was read: what was reviewed.
    pub head: String,
    /// Description.
    pub body: String,
    /// What was said, in the order of the page: first the conversation, then the lines.
    pub comments: Vec<Comment>,
    /// It is not ready to be reviewed.
    pub is_draft: bool,
    /// It cannot be merged without solving conflicts.
    pub has_conflicts: bool,
    /// It was merged from here.
    pub is_merged: bool,
    /// Checks that passed, failed and are not done.
    pub checks: (u32, u32, u32),
    /// Where each person who reviewed it stands.
    pub reviews: Vec<GivenReview>,
    /// The account of the user, when `gh` tells it.
    pub viewer: Option<String>,
}

impl Pull {
    /// Takes a new review of a person into where they stand: the last one counts, but a
    /// comment does not take an approval or a request for changes back.
    pub fn record_review(&mut self, given: GivenReview) {
        let before = self.reviews.iter_mut().find(|it| it.author == given.author);
        match before {
            Some(_) if given.state == ReviewState::Commented => {}
            Some(before) => *before = given,
            None => self.reviews.push(given),
        }
    }
}

/// What a person said about the whole pull request, the last that counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewState {
    /// It can go in.
    Approved,
    /// It cannot go in as it is.
    ChangesRequested,
    /// Neither one.
    Commented,
}

/// Where a reviewer stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GivenReview {
    /// Their account.
    pub author: String,
    /// What they said.
    pub state: ReviewState,
    /// It was said before the last commit.
    pub is_outdated: bool,
}

/// Something said about a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    /// Who said it.
    pub author: String,
    /// The file it is about, if it is about one.
    pub path: Option<PathBuf>,
    /// The line it is about.
    pub line: Option<u32>,
    /// The text.
    pub text: String,
}

/// The commits of a branch, and how many an assistant co-wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assisted {
    /// Commits since it left the base.
    pub commits: usize,
    /// Of those, the ones an assistant signed.
    pub assisted: usize,
    /// Who signed them.
    pub names: Vec<String>,
}

/// What happened to a declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ApiKind {
    /// It is gone.
    Removed,
    /// What it takes or gives is not the same.
    Signature,
    /// The same outside, something else inside.
    Body,
    /// It did not exist, and nothing names it.
    Unused,
}

impl ApiKind {
    /// In a few words.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Removed => "removed",
            Self::Signature => "signature changed",
            Self::Body => "changed inside",
            Self::Unused => "new, and nothing names it",
        }
    }
}

/// A public declaration that the change touches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiChange {
    /// What happened.
    pub kind: ApiKind,
    /// The file, relative to the root.
    pub path: PathBuf,
    /// `Type.member`, or the name alone.
    pub name: String,
    /// Where it is now, or was.
    pub line: u32,
    /// The other files that name it, in path order.
    pub users: Vec<PathBuf>,
}

/// What a report says about the new lines.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coverage {
    /// The report, as it was found.
    pub report: PathBuf,
    /// It is older than a changed file: it may be about other code.
    pub is_stale: bool,
    /// New lines that ran or could have run.
    pub measured: u32,
    /// Of those, the ones no test ran, by file.
    pub missed: Vec<(PathBuf, Vec<u32>)>,
}

/// Why a file needs no reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Skip {
    /// A tool wrote it.
    Generated,
    /// Only spaces and line breaks differ.
    Formatting,
    /// It changed its place, and at most what it says about its place.
    Moved,
    /// Only what it says it uses differs.
    Imports,
}

impl Skip {
    /// In a few words.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Generated => "generated",
            Self::Formatting => "only formatting",
            Self::Moved => "only moved",
            Self::Imports => "only imports",
        }
    }
}

/// How much an alert asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    /// Probably wrong: not to be approved before it is understood.
    Serious,
    /// Often fine, and worth a look.
    Look,
}

/// What was found, the most serious first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SignalKind {
    /// Looks like a password, key or token written in the code.
    Secret,
    /// A declaration takes something else, and calls to the old one are left.
    LeftBehind,
    /// An import that a rule of the project forbids.
    ForbiddenImport,
    /// Files that need each other, and did not.
    Cycle,
    /// A test is gone, and what it tested is not.
    TestGone,
    /// A file of tests is gone.
    TestDeleted,
    /// A test checks less than before.
    FewerChecks,
    /// A test checks that there is something, and no longer what it is.
    WeakerChecks,
    /// A test is skipped or ignored.
    TestSkipped,
    /// An error is caught and dropped.
    ErrorSwallowed,
    /// Code that only says that it is not written yet.
    Unwritten,
    /// A new function that is a copy of another one.
    Copied,
    /// A dependency the project did not have.
    NewDependency,
    /// A warning of the compiler or of a linter is silenced.
    CheckSilenced,
    /// How the project is built, checked or published.
    Pipeline,
    /// A comment that says that something is missing.
    LeftToDo,
}

impl SignalKind {
    /// What it says to the person who reviews.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Secret => "looks like a secret in the code",
            Self::LeftBehind => "changed, and calls to the old one are left",
            Self::ForbiddenImport => "breaks a rule of the project",
            Self::Cycle => "new cycle between files",
            Self::TestGone => "a test is gone",
            Self::TestDeleted => "a file of tests is gone",
            Self::FewerChecks => "a test checks less than before",
            Self::WeakerChecks => "a test checks something weaker",
            Self::TestSkipped => "a test is skipped",
            Self::ErrorSwallowed => "an error is dropped",
            Self::Unwritten => "not written yet",
            Self::Copied => "a copy of a function that already exists",
            Self::NewDependency => "new dependency",
            Self::CheckSilenced => "a warning is silenced",
            Self::Pipeline => "changes how it is built or checked",
            Self::LeftToDo => "left to be done",
        }
    }

    /// Why it matters.
    #[must_use]
    pub const fn why(self) -> &'static str {
        match self {
            Self::Secret => {
                "Whoever reads the repository can use it, also from the history after it is removed."
            }
            Self::LeftBehind => {
                "These calls fit no declaration of now: they fail, or reach something else."
            }
            Self::ForbiddenImport => {
                "The project decided that this side must not know the other one."
            }
            Self::Cycle => {
                "None of them can be understood, tested or moved without the others any more."
            }
            Self::TestGone => "What it checked may break from now on without anyone knowing.",
            Self::TestDeleted => "What it checked may break from now on without anyone knowing.",
            Self::FewerChecks => {
                "It may pass now because it looks at less, and not because the code is right."
            }
            Self::WeakerChecks => "It passes with a wrong value too.",
            Self::TestSkipped => "It looks like it is tested, and it is not.",
            Self::ErrorSwallowed => {
                "When this fails nobody will know, and what comes next runs on wrong data."
            }
            Self::Unwritten => "It fails for whoever gets there.",
            Self::Copied => "A mistake fixed in one stays in the other. Could it be used instead?",
            Self::NewDependency => "It should exist, be the one meant, and be worth trusting.",
            Self::CheckSilenced => "The warning may be right. The line does not say why it is not.",
            Self::Pipeline => {
                "It can turn the other checks off, and it runs with the keys of the project."
            }
            Self::LeftToDo => "Is it fine to go in without it?",
        }
    }

    /// How much it asks for.
    #[must_use]
    pub const fn level(self) -> Level {
        match self {
            Self::Copied
            | Self::NewDependency
            | Self::CheckSilenced
            | Self::Pipeline
            | Self::LeftToDo => Level::Look,
            _ => Level::Serious,
        }
    }
}

/// An alert: a place to look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signal {
    /// What was found.
    pub kind: SignalKind,
    /// The file, relative to the root.
    pub path: PathBuf,
    /// The line, when it is about one.
    pub line: Option<u32>,
    /// That line, the name of what it is about or what was counted.
    pub text: String,
    /// The other places that show it: who still calls it, or the original of a copy.
    #[serde(default)]
    pub also: Vec<(PathBuf, u32)>,
}
