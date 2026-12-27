//! How the project grew in the last weeks: size, long files, repeated code and cycles. Code
//! written in volume tends to get worse little by little, which no single change shows.
//!
//! Each week is read from a copy of its last commit, unpacked in a folder of the cache: the
//! explored project is only read.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::model::{Language, Languages, Project};
use crate::review::reading::is_generated;
use crate::{git, query, scan};

/// The project at the end of one week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Week {
    /// How many weeks ago; 0 is now.
    pub ago: u32,
    /// Short hash of the commit read.
    pub commit: String,
    /// Files of code.
    pub files: usize,
    /// Lines of code in them, without blank ones and comments.
    pub lines: usize,
    /// Files with more than [`LONG`] of those lines.
    pub long_files: usize,
    /// Lines that are also somewhere else.
    pub repeated: usize,
    /// Files that are part of a cycle of imports.
    pub in_cycles: usize,
}

/// Why there is no trend.
#[derive(Debug, thiserror::Error)]
pub enum TrendError {
    /// Git refused.
    #[error(transparent)]
    Git(#[from] git::GitError),
    /// A week could not be unpacked.
    #[error("could not unpack an old version: {0}")]
    Io(#[from] std::io::Error),
    /// A week could not be read.
    #[error("could not read an old version: {0}")]
    Scan(#[from] scan::ScanError),
}

/// From how many lines a file is long.
pub const LONG: usize = 500;
/// Old versions read at the same time: each takes memory and disk.
const AT_ONCE: usize = 2;
/// A folder of a reading this old is of one that did not end.
const ABANDONED: Duration = Duration::from_secs(30 * 60);
/// Lines in a row from which they count as repeated.
const WINDOW: usize = 6;

/// The last `weeks` weeks of the project at `root`, the oldest first, using `cache` to unpack
/// them. Weeks before the first commit are left out.
///
/// # Errors
///
/// See [`TrendError`].
pub fn weeks(
    root: &Path,
    weeks: u32,
    languages: &Languages,
    cache: &Path,
) -> Result<Vec<Week>, TrendError> {
    // One reading at a time: it is heavy on disk and memory.
    static RUNNING: Mutex<()> = Mutex::new(());
    let Ok(_running) = RUNNING.try_lock() else {
        return Err(failed("the weeks are already being read"));
    };
    sweep(cache);
    // The commit at the end of each week that had one.
    let mut ends: Vec<(u32, String)> = Vec::new();
    for ago in (0..weeks).rev() {
        let mut command = git::command(root);
        let before = format!("--before={ago}.weeks.ago");
        command.args(["rev-list", "-1", &before, "HEAD"]);
        let commit = git::output(&mut command)?.trim().to_owned();
        if !commit.is_empty() {
            ends.push((ago, commit.chars().take(8).collect()));
        }
    }
    let mut commits: Vec<&str> = ends.iter().map(|(_, commit)| commit.as_str()).collect();
    commits.dedup();
    let mut measured: HashMap<&str, Week> = HashMap::new();
    for some in commits.chunks(AT_ONCE) {
        let read = thread::scope(|scope| {
            let running: Vec<_> = some
                .iter()
                .map(|&commit| scope.spawn(move || week(root, commit, languages, cache)))
                .collect();
            running
                .into_iter()
                .map(|thread| {
                    thread
                        .join()
                        .unwrap_or_else(|_| Err(failed("a week was lost")))
                })
                .collect::<Vec<_>>()
        });
        for (commit, week) in some.iter().zip(read) {
            measured.insert(commit, week?);
        }
    }
    // A week without commits is as the one before.
    Ok(ends
        .iter()
        .filter_map(|(ago, commit)| {
            let week = measured.get(commit.as_str())?;
            Some(Week {
                ago: *ago,
                ..week.clone()
            })
        })
        .collect())
}

/// Removes the folders that a reading left when the program was closed in the middle of it.
fn sweep(cache: &Path) {
    let Ok(entries) = fs::read_dir(cache) else {
        return;
    };
    for entry in entries.flatten() {
        let is_ours = entry.file_name().to_string_lossy().starts_with("trend-");
        let age = entry.metadata().and_then(|data| data.modified());
        let is_old = age.is_ok_and(|time| time.elapsed().is_ok_and(|age| age > ABANDONED));
        if is_ours && is_old {
            // What cannot be removed now is tried again next time.
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Reads one old version, in a folder of its own that is removed afterwards.
fn week(
    root: &Path,
    commit: &str,
    languages: &Languages,
    cache: &Path,
) -> Result<Week, TrendError> {
    // Its own, also with two at once.
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let run = RUNS.fetch_add(1, Ordering::Relaxed);
    let folder = cache.join(format!("trend-{}-{run}", std::process::id()));
    let measured = unpack(root, commit, &folder).and_then(|()| {
        let project = scan::scan(&folder, 0, languages, |_| {})?;
        Ok(measure(&project, commit.to_owned()))
    });
    // Also after an error.
    let removed = fs::remove_dir_all(&folder);
    let measured = measured?;
    removed?;
    Ok(measured)
}

fn failed(what: &str) -> TrendError {
    std::io::Error::other(what.to_owned()).into()
}

/// The part of the repository that is explored, as it was at `commit`.
fn unpack(root: &Path, commit: &str, folder: &Path) -> Result<(), TrendError> {
    fs::create_dir_all(folder)?;
    let mut archive = git::command(root)
        .args(["archive", "--format=tar", commit])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut tar = Command::new("tar");
    tar.arg("-x").arg("-C").arg(folder);
    if let Some(output) = archive.stdout.take() {
        tar.stdin(output);
    }
    let unpacked = tar.status()?;
    let archived = archive.wait()?;
    if unpacked.success() && archived.success() {
        return Ok(());
    }
    Err(failed("git archive or tar failed"))
}

/// The numbers of a version, without the code that a tool wrote. `ago` is set afterwards.
fn measure(project: &Project, commit: String) -> Week {
    let code: Vec<PathBuf> = project
        .files
        .iter()
        .filter(|file| {
            file.language != Language::Unknown && !is_generated(&project.root, &file.path)
        })
        .map(|file| project.root.join(&file.path))
        .collect();
    let files: Vec<Vec<String>> = code.iter().map(|path| lines(path)).collect();
    let mut seen: HashMap<&[String], u32> = HashMap::new();
    for file in &files {
        for window in file.windows(WINDOW) {
            *seen.entry(window).or_default() += 1;
        }
    }
    let repeated = files.iter().map(|file| {
        let mut repeated = vec![false; file.len()];
        for (start, window) in file.windows(WINDOW).enumerate() {
            if seen.get(window).is_some_and(|&count| count > 1) {
                repeated[start..start + WINDOW].fill(true);
            }
        }
        repeated.into_iter().filter(|&line| line).count()
    });
    Week {
        ago: 0,
        commit,
        files: files.len(),
        lines: files.iter().map(Vec::len).sum(),
        long_files: files.iter().filter(|file| file.len() > LONG).count(),
        repeated: repeated.sum(),
        in_cycles: query::file_cycles(project).iter().map(Vec::len).sum(),
    }
}

/// The lines that say something.
fn lines(path: &Path) -> Vec<String> {
    let bytes = fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    text.lines()
        .map(str::trim)
        .filter(|line| {
            let is_noise = ["//", "/*", "*", "use ", "using ", "import "]
                .iter()
                .any(|start| line.starts_with(start));
            !is_noise && line.chars().any(char::is_alphanumeric)
        })
        .map(str::to_owned)
        .collect()
}
