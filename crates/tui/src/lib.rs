//! Terminal UI: the first, not the only one.
//!
//! There is only screen state, keys and drawing here. Every fact about the project
//! comes from `telescope-rs-core`.
//!
//! The cycle is: key or event → [`action::Action`] → [`app::update`] → new
//! [`state::App`] and a list of [`state::Effect`] → [`view::draw`].

use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use telescope_rs_core::languages::{self, LanguageError};
use telescope_rs_core::model::Languages;
use telescope_rs_core::review::brief;
use telescope_rs_core::rules::{self, RulesError};
use telescope_rs_core::scan::diff::{Against, DiffError};
use telescope_rs_core::scan::{self, ScanError};
use telescope_rs_core::trend;

use crate::theme::file::ThemeError;

pub mod action;
pub mod app;
pub mod ask;
pub mod axis;
pub mod bars;
pub mod canvas;
pub mod cards;
pub mod columns;
pub mod command;
pub mod commit_graph;
pub mod files;
pub mod graph;
mod host;
pub mod keymap;
pub mod keys;
pub mod layout;
pub mod lines;
pub mod lists;
pub mod motion;
pub mod names;
pub mod panel;
pub mod popup;
pub mod reader;
pub mod report;
pub mod reviewed;
pub mod scroll;
pub mod selection;
pub mod settings;
pub mod state;
mod terminal;
pub mod theme;
pub mod tiles;
pub mod trail;
pub mod view;
pub mod windows;

/// Explores the structure of a software project in the terminal.
#[derive(Debug, Clone, clap::Parser)]
#[command(name = "tscope", version, args_conflicts_with_subcommands = true)]
pub struct Cli {
    /// Something to do instead of opening the screen.
    #[command(subcommand)]
    pub command: Option<Command>,
    /// Project folder.
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Days considered in the heat map.
    #[arg(long, default_value_t = 90)]
    pub churn_days: u32,
    /// Print the project instead of opening the screen.
    #[arg(long, value_name = "FORMAT")]
    pub export: Option<Format>,
    /// Review what changed since this branch, tag or commit, also what is not committed; without
    /// one, only what is not committed. `d` shows the review.
    #[arg(long, value_name = "BRANCH", num_args = 0..=1, default_missing_value = "HEAD")]
    pub diff: Option<String>,
    /// Review a pull request of GitHub: this number, or the one of the current branch. It asks
    /// `gh`, which must be installed and signed in.
    #[arg(long, value_name = "NUMBER", num_args = 0..=1, conflicts_with = "diff")]
    pub pr: Option<Option<u64>>,
    /// Colors, by the name of the theme, only this time. `T` lists the themes and keeps the choice.
    #[arg(long, value_name = "NAME")]
    pub theme: Option<String>,
    /// Neovim address, if it is not detected (`:echo v:servername`).
    #[arg(long, value_name = "SOCKET")]
    pub nvim: Option<PathBuf>,
}

impl Cli {
    /// What to compare the project with, if anything was asked for.
    #[must_use]
    pub fn against(&self) -> Option<Against> {
        let base = self.diff.clone().map(Against::Base);
        base.or_else(|| self.pr.map(Against::Pull))
    }
}

/// Tasks that do not open the screen.
#[derive(Debug, Clone, clap::Subcommand)]
pub enum Command {
    /// Check the rules in `telescope-rs.toml`. Fails if any import breaks them.
    Check {
        /// Project folder.
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Fail only on what is new since this branch: forbidden imports and cycles.
        #[arg(long)]
        base: Option<String>,
    },
    /// Say what a change may break, what to read with care and what to skip, without a screen.
    Review {
        /// Project folder.
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Compare with this branch, tag or commit. Without it, with the default branch of
        /// the repository or, on that branch, with the last commit.
        #[arg(long)]
        base: Option<String>,
        /// How to say it.
        #[arg(long, value_enum, default_value_t = ReviewFormat::Text)]
        format: ReviewFormat,
        /// Which alerts make it fail.
        #[arg(long, value_enum, default_value_t = FailOn::Never, value_name = "LEVEL")]
        fail_on: FailOn,
    },
    /// Show how the project grew in the last weeks.
    Trend {
        /// Project folder.
        #[arg(default_value = ".")]
        path: PathBuf,
        /// How many weeks to look back.
        #[arg(long, default_value_t = 8)]
        weeks: u32,
    },
    /// Add, remove or list the languages that this program reads.
    #[command(subcommand)]
    Language(LanguageCommand),
}

/// What to do with the languages.
#[derive(Debug, Clone, clap::Subcommand)]
pub enum LanguageCommand {
    /// Show the languages that are read, and where the added ones are.
    List,
    /// Add a language, or replace it, from the file that describes it.
    Add {
        /// Description, in TOML.
        file: PathBuf,
    },
    /// Remove an added language.
    Remove {
        /// Name of its file, without `.toml`.
        name: String,
    },
}

/// Formats of `tscope review`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ReviewFormat {
    /// For a person, or an assistant, in a terminal.
    Text,
    /// For a comment on a pull request.
    Markdown,
    /// Annotations on the lines of a pull request, in GitHub Actions.
    Github,
    /// For another program.
    Json,
}

/// Which alerts make `tscope review` fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum FailOn {
    /// None: it only informs.
    Never,
    /// The ones that are probably wrong.
    Serious,
    /// Any of them.
    Any,
}

/// Formats of `--export`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    /// Everything that is known.
    Json,
    /// Diagram of the modules.
    Mermaid,
}

/// Failure that ends the program.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The terminal refused full-screen mode or key reading.
    #[error("terminal failure: {0}")]
    Terminal(#[from] std::io::Error),
    /// The project could not be read.
    #[error(transparent)]
    Scan(#[from] ScanError),
    /// The rules could not be checked.
    #[error(transparent)]
    Rules(#[from] RulesError),
    /// A language could not be added or removed.
    #[error(transparent)]
    Language(#[from] LanguageError),
    /// There is no folder for the settings of the user.
    #[error("neither XDG_CONFIG_HOME nor HOME is set: there is nowhere to keep languages")]
    NoSettings,
    /// The branches could not be compared.
    #[error(transparent)]
    Diff(#[from] DiffError),
    /// The theme asked for cannot be used.
    #[error(transparent)]
    Theme(#[from] ThemeError),
    /// The weeks could not be read.
    #[error(transparent)]
    Trend(#[from] trend::TrendError),
    /// The text could not be written.
    #[error("could not write the output: {0}")]
    Output(std::io::Error),
    /// The project could not be written as JSON.
    #[error("could not export: {0}")]
    Export(#[from] serde_json::Error),
    /// The core ended before the user asked to quit. It only happens on a bug.
    #[error("the project reader stopped unexpectedly")]
    CoreStopped,
}

/// Does what was asked for. By default, opens the screen and only returns when the user
/// quits; the terminal is always restored, also on `panic`.
///
/// # Errors
///
/// See [`RunError`].
pub fn run(cli: &Cli) -> Result<ExitCode, RunError> {
    if let Some(Command::Language(command)) = &cli.command {
        return language(command);
    }
    if let Some(Command::Review {
        path,
        base,
        format,
        fail_on,
    }) = &cli.command
    {
        let against = base.clone().map_or(Against::Work, Against::Base);
        // Nothing here says how often a file changes.
        let (project, readings) = scan::scan_in_steps(path, 0, &added_languages(), |_| {}, |_| {})?;
        let diff = scan::diff::compare_read(&project, &readings, &against)?;
        let diff = diff.unwrap_or_default();
        print(&match format {
            ReviewFormat::Text => report::review::text(&project, &diff),
            ReviewFormat::Markdown => report::review::markdown(&project, &diff),
            ReviewFormat::Github => report::review::annotations(&diff),
            ReviewFormat::Json => {
                serde_json::to_string_pretty(&report::review::json(&project, &diff))?
            }
        })?;
        let brief = brief::brief(&diff.review);
        let fails = match fail_on {
            FailOn::Never => false,
            FailOn::Serious => brief.serious > 0,
            FailOn::Any => !brief.alerts.is_empty(),
        };
        return Ok(if fails {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        });
    }
    if let Some(Command::Trend { path, weeks }) = &cli.command {
        let cache = settings::cache().ok_or(RunError::NoSettings)?;
        let found = trend::weeks(path, *weeks, &added_languages(), &cache)?;
        print(&report::trend(&found))?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(Command::Check {
        path,
        base: Some(base),
    }) = &cli.command
    {
        let project = scan::scan(path, cli.churn_days, &added_languages(), |_| {})?;
        // A rule about nothing would pass in silence.
        if project.root.join(rules::FILE).exists() {
            rules::check(&project, &rules::read(&project.root)?)?;
        }
        let diff = scan::diff::since(&project, base)?;
        let in_ci = std::env::var_os("GITHUB_ACTIONS").is_some();
        print(&report::new_problems(&project, &diff, in_ci))?;
        let review = &diff.review;
        return Ok(
            if review.new_violations.is_empty() && review.new_cycles.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            },
        );
    }
    if let Some(Command::Check { path, .. }) = &cli.command {
        let project = scan::scan(path, cli.churn_days, &added_languages(), |_| {})?;
        let rules = rules::read(&project.root)?;
        let violations = rules::check(&project, &rules)?;
        print(&report::violations(&project, &rules, &violations))?;
        return Ok(if violations.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    match cli.export {
        Some(format) => {
            let (mut project, readings) = scan::scan_in_steps(
                &cli.path,
                cli.churn_days,
                &added_languages(),
                |_| {},
                |_| {},
            )?;
            if let Some(against) = cli.against() {
                project.diff = scan::diff::compare_read(&project, &readings, &against)?;
            }
            let text = match format {
                Format::Json => serde_json::to_string_pretty(&project)?,
                Format::Mermaid => report::mermaid(&project),
            };
            print(&text)?;
        }
        None => terminal::run(cli)?,
    }
    Ok(ExitCode::SUCCESS)
}

/// The languages of the user. Those that cannot be used are only reported.
fn added_languages() -> Languages {
    let Some(folder) = settings::languages() else {
        return Languages::default();
    };
    let (languages, invalid) = languages::load(&folder);
    for error in invalid {
        eprintln!("{error}");
    }
    languages
}

fn language(command: &LanguageCommand) -> Result<ExitCode, RunError> {
    let folder = settings::languages().ok_or(RunError::NoSettings)?;
    match command {
        LanguageCommand::List => {
            let (languages, invalid) = languages::load(&folder);
            print(&report::languages(&folder, &languages, &invalid))?;
        }
        LanguageCommand::Add { file } => {
            let added = languages::add(&folder, file)?;
            let files = added.files.join(", ");
            let mut text = format!("added {}: {files}", added.name);
            if let Some(server) = &added.server {
                // The user must know what their projects will start.
                text += &format!("\nits server is `{}`", server.command.join(" "));
            }
            print(&text)?;
        }
        LanguageCommand::Remove { name } => {
            languages::remove(&folder, name)?;
            print(&format!("removed {name}"))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Writes `text` to the output. Whoever reads it may stop early, as `head` does.
fn print(text: &str) -> Result<(), RunError> {
    let mut output = std::io::stdout().lock();
    match writeln!(output, "{}", text.trim_end()).and_then(|()| output.flush()) {
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        written => written.map_err(RunError::Output),
    }
}
