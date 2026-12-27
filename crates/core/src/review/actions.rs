//! The runs of the Actions of GitHub, their jobs and why one failed, asked to `gh`. It only
//! reads.

use std::path::Path;

use serde::Deserialize;

use super::pull::{PullError, run};

/// How many runs are listed.
const RUNS: &str = "50";

/// Lines kept of the log of a failure: the reason is at the end.
const LOG_LINES: usize = 200;

/// How a run, a job or a step is going.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Done, with success.
    Passed,
    /// Done, without it.
    Failed,
    /// Being done.
    Running,
    /// Not started yet.
    Waiting,
    /// Skipped or cancelled.
    Skipped,
}

impl State {
    /// From the `status` and the `conclusion` that GitHub gives.
    fn of(status: &str, conclusion: &str) -> Self {
        match (status, conclusion) {
            ("in_progress", _) => Self::Running,
            ("completed", "success" | "neutral") => Self::Passed,
            ("completed", "skipped" | "cancelled") => Self::Skipped,
            ("completed", _) => Self::Failed,
            _ => Self::Waiting,
        }
    }

    /// It may still change.
    #[must_use]
    pub const fn is_going(self) -> bool {
        matches!(self, Self::Running | Self::Waiting)
    }
}

/// A run of a workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// What `gh` knows it by.
    pub id: u64,
    /// Title, usually the one of the commit or pull request.
    pub title: String,
    /// Name of the workflow.
    pub workflow: String,
    /// Branch it ran for.
    pub branch: String,
    /// How it goes.
    pub state: State,
    /// When it was asked for, in seconds since 1970.
    pub time: i64,
}

/// A job of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// What `gh` knows it by.
    pub id: u64,
    /// Name.
    pub name: String,
    /// How it goes.
    pub state: State,
    /// How long it took, once done.
    pub seconds: Option<u64>,
    /// Its steps, in order.
    pub steps: Vec<(String, State)>,
}

/// The newest runs of the repository, or those of a commit.
///
/// # Errors
///
/// See [`PullError`].
pub fn runs(root: &Path, commit: Option<&str>) -> Result<Vec<Run>, PullError> {
    let fields = "databaseId,displayTitle,workflowName,headBranch,status,conclusion,createdAt";
    let mut list = vec!["run", "list", "--limit", RUNS, "--json", fields];
    if let Some(commit) = commit {
        list.extend(["--commit", commit]);
    }
    Ok(parse_runs(&run(root, &list)?)?)
}

/// The jobs of a run, with their steps.
///
/// # Errors
///
/// See [`PullError`].
pub fn jobs(root: &Path, id: u64) -> Result<Vec<Job>, PullError> {
    let answer = run(root, &["run", "view", &id.to_string(), "--json", "jobs"])?;
    Ok(parse_jobs(&answer)?)
}

/// The end of the log of the steps of a job that failed.
///
/// # Errors
///
/// See [`PullError`].
pub fn failure(root: &Path, job: u64) -> Result<Vec<String>, PullError> {
    let job = job.to_string();
    let answer = run(root, &["run", "view", "--job", &job, "--log-failed"])?;
    Ok(log_lines(&answer))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedRun {
    database_id: u64,
    display_title: String,
    workflow_name: String,
    head_branch: String,
    status: String,
    conclusion: Option<String>,
    created_at: String,
}

fn parse_runs(answer: &str) -> Result<Vec<Run>, serde_json::Error> {
    let runs: Vec<ListedRun> = serde_json::from_str(answer)?;
    let runs = runs.into_iter().map(|run| Run {
        id: run.database_id,
        state: State::of(&run.status, run.conclusion.as_deref().unwrap_or_default()),
        time: seconds(&run.created_at).unwrap_or_default(),
        title: run.display_title,
        workflow: run.workflow_name,
        branch: run.head_branch,
    });
    Ok(runs.collect())
}

#[derive(Deserialize)]
struct Viewed {
    jobs: Vec<ViewedJob>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewedJob {
    database_id: u64,
    name: String,
    status: String,
    conclusion: Option<String>,
    started_at: Option<String>,
    completed_at: Option<String>,
    #[serde(default)]
    steps: Vec<ViewedStep>,
}

#[derive(Deserialize)]
struct ViewedStep {
    name: String,
    status: String,
    conclusion: Option<String>,
}

fn parse_jobs(answer: &str) -> Result<Vec<Job>, serde_json::Error> {
    let viewed: Viewed = serde_json::from_str(answer)?;
    let jobs = viewed.jobs.into_iter().map(|job| {
        let state = State::of(&job.status, job.conclusion.as_deref().unwrap_or_default());
        let at = |text: &Option<String>| seconds(text.as_deref()?);
        let took = at(&job.started_at).zip(at(&job.completed_at));
        let took = took.filter(|_| !state.is_going());
        Job {
            id: job.database_id,
            name: job.name,
            state,
            seconds: took.and_then(|(start, end)| u64::try_from(end - start).ok()),
            steps: job
                .steps
                .into_iter()
                .map(|step| {
                    let conclusion = step.conclusion.unwrap_or_default();
                    (step.name, State::of(&step.status, &conclusion))
                })
                .collect(),
        }
    });
    Ok(jobs.collect())
}

/// `2026-12-27T02:38:37Z` in seconds since 1970. GitHub always answers in UTC.
fn seconds(text: &str) -> Option<i64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let time = number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
    // Days since 1970, counting the years from March, so that February is the last month.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some(days * 86_400 + time)
}

/// Each line is `job<tab>step<tab>time text`; only the text says something.
fn log_lines(answer: &str) -> Vec<String> {
    let lines: Vec<&str> = answer.lines().collect();
    let last = lines.len().saturating_sub(LOG_LINES);
    let text = lines[last..].iter().map(|line| {
        let line = line.splitn(3, '\t').last().unwrap_or(line);
        let line = line.trim_start_matches('\u{feff}');
        let line = match line.split_once(' ') {
            Some((time, text)) if seconds(time).is_some() => text,
            _ => line,
        };
        plain(line)
    });
    text.collect()
}

/// Without the codes of color of a terminal, nor anything else that would move its cursor.
fn plain(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(char) = chars.next() {
        match char {
            // `ESC [ … letter`.
            '\u{1b}' => {
                chars.find(char::is_ascii_alphabetic);
            }
            '\t' => text.push_str("    "),
            char if char.is_control() => {}
            char => text.push(char),
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2000-03-01T12:00:01Z"), Some(951_912_001));
        assert_eq!(seconds("nothing"), None);
    }

    #[test]
    fn jobs_and_logs_are_understood() {
        let answer = r#"{"jobs":[{"databaseId":1,"name":"build","status":"completed",
            "conclusion":"failure","startedAt":"2026-01-01T00:00:00Z",
            "completedAt":"2026-01-01T00:01:05Z",
            "steps":[{"name":"test","status":"in_progress","conclusion":""}]}]}"#;
        let jobs = parse_jobs(answer);
        let job = jobs.ok().and_then(|jobs| jobs.into_iter().next());
        let job = job.map(|job| (job.state, job.seconds, job.steps));
        let steps = vec![("test".to_owned(), State::Running)];
        assert_eq!(job, Some((State::Failed, Some(65), steps)));

        let log = "build\ttest\t2026-01-01T00:00:00.5Z \u{1b}[31merror\u{1b}[0m: no\n";
        assert_eq!(log_lines(log), ["error: no"]);
    }
}
