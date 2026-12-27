//! The questions for git and their answers. They may take a while, so each one runs away from
//! the thread that draws. What to do with the answers is in [`crate::app::git`].

use std::path::{Path, PathBuf};

use telescope_rs_core::git::{
    self, Blame, Comparison, Contributor, Entry, Filter, GraphRow, Hunk, Page, Patch, RefKind,
    Reference, Worktree,
};
use telescope_rs_core::model::Commit;
use telescope_rs_core::model::Languages;
use telescope_rs_core::review::actions;
use telescope_rs_core::review::pull::{self, PullError};
use telescope_rs_core::source::Source;
use telescope_rs_core::trend::{self, Week};

/// How many commits a list shows.
const COMMITS: usize = 300;

/// How many the graph shows.
const GRAPH: usize = 500;

/// A question for git, which may take a while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Who changed each line of a file.
    Blame(Version),
    /// Where a file is not as in the last commit.
    Hunks(PathBuf),
    /// Commits a file had, to walk through its past.
    Revisions(PathBuf),
    /// A file as it was.
    Source(Version),
    /// A list for a dialog.
    List(List),
    /// Changes, for the dialog of a commit.
    Patch(Shown),
    /// A file whole, with what changed in it since the commit.
    Whole(String, PathBuf),
    /// The list on the screen once more, to see what changed.
    Follow(List),
    /// Address of something on the site of the repository.
    Link(Page),
}

/// A file, relative to the root, at a commit or as it is on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// Path it had then.
    pub path: PathBuf,
    /// Hash; `None` is the disk.
    pub hash: Option<String>,
}

/// Lists that git answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum List {
    /// Commits.
    Commits(Filter),
    /// Who touched a file or folder.
    People(PathBuf),
    /// Commits of all the branches, with their lines.
    Graph,
    /// Branches or tags.
    References(RefKind),
    /// Changes put aside.
    Stashes,
    /// Folders with the repository checked out.
    Worktrees,
    /// Files that are not as in the last commit.
    Changes,
    /// The current branch against a branch, tag or commit.
    Comparison(String),
    /// Open pull requests, asked to `gh`.
    Pulls,
    /// How the project grew in the last weeks.
    Trend,
    /// Runs of the Actions, all of them or those of a commit, asked to `gh`.
    Actions(Option<String>),
    /// Jobs of a run.
    Jobs(u64),
    /// Log of a job that failed.
    JobLog(u64),
}

impl List {
    /// It is the Actions, which change by themselves and are asked again.
    #[must_use]
    pub const fn is_followed(&self) -> bool {
        matches!(self, Self::Actions(_) | Self::Jobs(_))
    }
}

/// What the dialog of a commit shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// A commit, by its hash.
    Commit(String),
    /// What is not committed.
    Changes,
    /// What the current branch changed since it left this one.
    Since(String),
    /// The same, with what is not committed.
    Review(String),
    /// What a pull request says. It is already in the project: git is not asked.
    Pull,
}

/// What git answered, with the question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// What was asked.
    pub request: Request,
    /// The answer, or why there is none.
    pub reply: Result<Reply, String>,
}

/// Answers, in the order of the questions.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Reply {
    Blame(Blame),
    Hunks(Vec<Hunk>),
    Commits(Vec<Entry>),
    Source(Source),
    People(Vec<Contributor>),
    Graph(Vec<GraphRow>),
    References(Vec<Reference>),
    Stashes(Vec<(String, Commit)>),
    Worktrees(Vec<Worktree>),
    Comparison(Box<Comparison>),
    Pulls(Vec<pull::Listed>),
    Trend(Vec<Week>),
    Actions(Vec<actions::Run>),
    Jobs(Vec<actions::Job>),
    JobLog(Vec<String>),
    Patch(Patch),
    Link(String),
}

/// Runs git in `root`. Not for the thread that draws.
#[must_use]
pub fn ask(root: &Path, languages: &Languages, request: Request) -> Answer {
    // Unpacks old versions, which takes a while.
    if request == Request::List(List::Trend) {
        let reply = crate::settings::cache()
            .ok_or_else(|| "neither XDG_CACHE_HOME nor HOME is set".to_owned())
            .and_then(|cache| {
                trend::weeks(root, WEEKS, languages, &cache).map_err(|error| error.to_string())
            });
        return Answer {
            request,
            reply: reply.map(Reply::Trend),
        };
    }
    // Not git's.
    if let Some(reply) = ask_github(root, &request) {
        return Answer {
            request,
            reply: reply.map_err(|error| error.to_string()),
        };
    }
    let reply = match &request {
        Request::Blame(Version { path, hash }) => {
            git::blame(root, path, hash.as_deref()).map(Reply::Blame)
        }
        Request::Hunks(path) => git::hunks(root, path).map(Reply::Hunks),
        Request::Revisions(path) => {
            git::commits(root, &about(path.clone()), COMMITS).map(Reply::Commits)
        }
        Request::Source(Version { path, hash }) => {
            let hash = hash.as_deref().unwrap_or("HEAD");
            git::file_at(root, languages, hash, path).map(Reply::Source)
        }
        Request::List(list) => match list {
            // Answered above.
            List::Pulls | List::Actions(_) | List::Jobs(_) | List::JobLog(_) | List::Trend => {
                Ok(Reply::Pulls(Vec::new()))
            }
            List::Commits(filter) => git::commits(root, filter, COMMITS).map(Reply::Commits),
            List::People(path) => git::contributors(root, path).map(Reply::People),
            List::Graph => git::graph(root, GRAPH).map(Reply::Graph),
            List::References(kind) => git::references(root, *kind).map(Reply::References),
            List::Stashes => git::stashes(root).map(Reply::Stashes),
            List::Worktrees => git::worktrees(root).map(Reply::Worktrees),
            List::Changes => git::changes(root).map(Reply::Patch),
            List::Comparison(other) => {
                git::compare(root, other, COMMITS).map(|found| Reply::Comparison(Box::new(found)))
            }
        },
        Request::Patch(shown) => match shown {
            Shown::Commit(hash) => git::show(root, hash).map(Reply::Patch),
            Shown::Changes => git::changes(root).map(Reply::Patch),
            Shown::Since(other) => {
                git::compare(root, other, 1).map(|found| Reply::Patch(found.patch))
            }
            Shown::Review(base) => git::since(root, base).map(|found| Reply::Patch(found.patch)),
            Shown::Pull => Ok(Reply::Patch(git::Patch {
                commit: None,
                body: String::new(),
                lines: Vec::new(),
                is_cut: false,
            })),
        },
        // Answered above: only the Actions are followed.
        Request::Follow(_) => Ok(Reply::Pulls(Vec::new())),
        Request::Link(page) => git::link(root, page).map(Reply::Link),
        Request::Whole(commit, path) => git::whole(root, commit, path).map(Reply::Patch),
    };
    Answer {
        request,
        reply: reply.map_err(|error| error.to_string()),
    }
}

/// The answer of `gh`, for what is asked to it.
fn ask_github(root: &Path, request: &Request) -> Option<Result<Reply, PullError>> {
    let (Request::List(list) | Request::Follow(list)) = request else {
        return None;
    };
    match list {
        List::Pulls => Some(pull::list(root).map(Reply::Pulls)),
        List::Actions(commit) => Some(actions::runs(root, commit.as_deref()).map(Reply::Actions)),
        List::Jobs(run) => Some(actions::jobs(root, *run).map(Reply::Jobs)),
        List::JobLog(job) => Some(actions::failure(root, *job).map(Reply::JobLog)),
        _ => None,
    }
}

/// How many weeks the trend looks back.
pub const WEEKS: u32 = 8;

/// Commits that touched a file or folder.
#[must_use]
pub fn about(path: PathBuf) -> Filter {
    Filter {
        path,
        ..Filter::default()
    }
}

/// The views of the git dialog, in the order of its tabs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    /// Commits of all the branches.
    #[default]
    Graph,
    /// What is not committed.
    Changes,
    /// Local branches.
    Branches,
    /// Branches of the remotes.
    Remotes,
    /// Tags.
    Tags,
    /// Changes put aside.
    Stashes,
    /// Folders with the repository checked out.
    Worktrees,
    /// Everyone who made commits.
    People,
    /// The last weeks.
    Trend,
    /// Open pull requests.
    Pulls,
    /// Runs of the Actions.
    Actions,
}

impl Tab {
    /// All of them, in order.
    pub const ALL: [Self; 11] = [
        Self::Graph,
        Self::Changes,
        Self::Branches,
        Self::Remotes,
        Self::Tags,
        Self::Stashes,
        Self::Worktrees,
        Self::People,
        Self::Pulls,
        Self::Actions,
        Self::Trend,
    ];

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Graph => "Graph",
            Self::Changes => "Changes",
            Self::Branches => "Branches",
            Self::Remotes => "Remotes",
            Self::Tags => "Tags",
            Self::Stashes => "Stashes",
            Self::Worktrees => "Worktrees",
            Self::People => "People",
            Self::Pulls => "PRs",
            Self::Actions => "Actions",
            Self::Trend => "Trend",
        }
    }

    /// What git is asked for it.
    #[must_use]
    pub const fn list(self) -> List {
        match self {
            Self::Graph => List::Graph,
            Self::Changes => List::Changes,
            Self::Branches => List::References(RefKind::Branch),
            Self::Remotes => List::References(RefKind::Remote),
            Self::Tags => List::References(RefKind::Tag),
            Self::Stashes => List::Stashes,
            Self::Worktrees => List::Worktrees,
            Self::People => List::People(PathBuf::new()),
            Self::Pulls => List::Pulls,
            Self::Actions => List::Actions(None),
            Self::Trend => List::Trend,
        }
    }

    /// The one after or before, going around.
    #[must_use]
    pub fn beside(self, forward: bool) -> Self {
        let count = Self::ALL.len();
        let own = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(own + if forward { 1 } else { count - 1 }) % count]
    }
}
