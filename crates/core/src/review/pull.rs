//! Reads a pull request of GitHub with its `gh` program, which has the account of the user. It
//! reads only when asked for; what changes a pull request is in [`super::act`](crate::review::act).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use serde::Deserialize;
use serde_json::Value;

use crate::model::{Comment, GivenReview, Pull, ReviewState};

/// Why the pull request cannot be reviewed.
#[derive(Debug, thiserror::Error)]
pub enum PullError {
    /// `gh` did not run.
    #[error("could not run gh, the program of GitHub")]
    NotRun(#[from] io::Error),
    /// `gh` refused.
    #[error("gh: {0}")]
    Refused(String),
    /// The answer is not what is expected.
    #[error("unexpected answer of gh")]
    Unexpected(#[from] serde_json::Error),
    /// The files on the disk are not those of the pull request.
    #[error("the pull request #{0} is not checked out")]
    NotCheckedOut(u64),
}

/// A pull request and where it is.
#[derive(Debug)]
pub struct Found {
    /// What it says.
    pub pull: Pull,
    /// Branch it goes into.
    pub base: String,
    /// Branch it comes from.
    pub branch: String,
    /// Last commit of it.
    pub head: String,
}

/// A pull request in the list of the open ones.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    /// Its number.
    pub number: u64,
    /// Title.
    pub title: String,
    /// Who opened it.
    #[serde(deserialize_with = "login")]
    pub author: String,
    /// Branch it comes from.
    pub head_ref_name: String,
    /// Branch it goes into.
    pub base_ref_name: String,
    /// It is not ready to be reviewed.
    #[serde(default)]
    pub is_draft: bool,
    /// What the reviews add up to, as GitHub says it; empty when the branch asks for none.
    #[serde(default)]
    pub review_decision: String,
}

fn login<'de, D: serde::Deserializer<'de>>(value: D) -> Result<String, D::Error> {
    Ok(name(Option::deserialize(value)?.as_ref()))
}

/// How many pull requests are listed.
pub const MOST: usize = 100;

/// The open pull requests, the newest first.
///
/// # Errors
///
/// See [`PullError`].
pub fn list(root: &Path) -> Result<Vec<Listed>, PullError> {
    let fields = "number,title,author,headRefName,baseRefName,isDraft,reviewDecision";
    let most = MOST.to_string();
    let answer = run(root, &["pr", "list", "--limit", &most, "--json", fields])?;
    Ok(serde_json::from_str(&answer)?)
}

/// The pull request of this number, or the one of the current branch.
///
/// # Errors
///
/// See [`PullError`].
pub fn read(root: &Path, number: Option<u64>) -> Result<Found, PullError> {
    let fields = "number,title,body,url,baseRefName,headRefName,headRefOid,comments,reviews,\
        isDraft,mergeable,statusCheckRollup";
    let asked = number.map(|number| number.to_string());
    let mut view = vec!["pr", "view"];
    view.extend(asked.as_deref());
    view.extend(["--json", fields]);
    // With the number, the three questions go at once; without it, the first one tells it.
    let (found, lines, me) = thread::scope(|scope| {
        let early = number.map(|number| scope.spawn(move || lines_of(root, number, None)));
        let me = scope.spawn(|| run(root, &["api", "user", "--jq", ".login"]));
        let found = run(root, &view).and_then(|answer| Ok(parse(&answer)?));
        // Another server than GitHub's own is only known from the address of the pull request.
        let elsewhere = found
            .as_ref()
            .ok()
            .and_then(|found| host(&found.pull.url))
            .filter(|host| host != "github.com");
        let lines = match (early, &found) {
            (Some(early), _) if elsewhere.is_none() => {
                early.join().unwrap_or_else(|_| Ok(Vec::new()))
            }
            (_, Ok(found)) => lines_of(root, found.pull.number, elsewhere.as_deref()),
            (_, Err(_)) => Ok(Vec::new()),
        };
        // Who is reviewing, to show their own review apart. Without it, nothing is lost.
        (found, lines, me.join().ok().and_then(Result::ok))
    });
    let mut found = found?;
    found.pull.comments.extend(lines?);
    found.pull.viewer = me
        .map(|login| login.trim().to_owned())
        .filter(|login| !login.is_empty());
    Ok(found)
}

/// The comments on the lines, which are only given by the API.
fn lines_of(root: &Path, number: u64, host: Option<&str>) -> Result<Vec<Comment>, PullError> {
    // `gh` fills in the repository from the remote of the folder.
    let path = format!("repos/{{owner}}/{{repo}}/pulls/{number}/comments");
    let mut list = vec!["api", "--method", "GET", "--paginate", &path, "--jq", ".[]"];
    if let Some(host) = host {
        list.extend(["--hostname", host]);
    }
    Ok(parse_lines(&run(root, &list)?)?)
}

/// The branch the pull request of this number goes into: all a copy needs to be made.
///
/// # Errors
///
/// See [`PullError`].
pub fn base(root: &Path, number: u64) -> Result<String, PullError> {
    let number = number.to_string();
    let view = [
        "pr",
        "view",
        &number,
        "--json",
        "baseRefName",
        "--jq",
        ".baseRefName",
    ];
    Ok(run(root, &view)?.trim().to_owned())
}

pub(super) fn run(root: &Path, arguments: &[&str]) -> Result<String, PullError> {
    let output = Command::new("gh")
        .args(arguments)
        .current_dir(root)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .output()?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let message = String::from_utf8_lossy(&output.stderr);
    let mut message = message.lines().next().unwrap_or("nothing found").to_owned();
    // The reason of a refusal of the API is in its answer: `Validation Failed` says little.
    if let Some(reason) = reason(&output.stdout) {
        message = format!("{message}: {reason}");
    }
    Err(PullError::Refused(message))
}

/// The first reason in `{"errors":["Can not approve your own pull request"]}`.
fn reason(answer: &[u8]) -> Option<String> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let error = answer["errors"].get(0)?;
    let text = error.as_str().or_else(|| error["message"].as_str());
    text.map(str::to_owned)
}

fn host(url: &str) -> Option<String> {
    let after = url.split_once("://")?.1;
    Some(after.split('/').next()?.to_owned())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    url: String,
    base_ref_name: String,
    head_ref_name: String,
    head_ref_oid: String,
    #[serde(default)]
    comments: Vec<Said>,
    #[serde(default)]
    reviews: Vec<Said>,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    mergeable: String,
    #[serde(default)]
    status_check_rollup: Option<Vec<Value>>,
}

#[derive(Debug, Deserialize)]
struct Said {
    author: Option<Author>,
    #[serde(default)]
    body: String,
    /// Of a review: `APPROVED`, `CHANGES_REQUESTED`, `COMMENTED` or `DISMISSED`.
    #[serde(default)]
    state: String,
    /// Of a review: the commit it was made on.
    #[serde(default)]
    commit: Option<Oid>,
}

#[derive(Debug, Deserialize)]
struct Oid {
    oid: String,
}

/// Puts on the pull request where each reviewer stands, from their reviews in order: a
/// dismissed one does not count.
fn hear(pull: &mut Pull, reviews: &[Said]) {
    for said in reviews {
        let author = name(said.author.as_ref());
        let state = match said.state.as_str() {
            "APPROVED" => ReviewState::Approved,
            "CHANGES_REQUESTED" => ReviewState::ChangesRequested,
            "COMMENTED" => ReviewState::Commented,
            "DISMISSED" => {
                pull.reviews.retain(|review| review.author != author);
                continue;
            }
            _ => continue,
        };
        let is_outdated = said.commit.as_ref().is_some_and(|it| it.oid != pull.head);
        pull.record_review(GivenReview {
            author,
            state,
            is_outdated,
        });
    }
}

/// Checks that passed, failed and are not done.
pub(super) fn checks(rollup: Option<&[Value]>) -> (u32, u32, u32) {
    let mut checks = (0, 0, 0);
    for check in rollup.unwrap_or_default() {
        // A check run has a status and a conclusion; a status of a commit only has a state.
        let said = [&check["conclusion"], &check["state"]];
        let said = said
            .iter()
            .find_map(|value| value.as_str().filter(|it| !it.is_empty()));
        match said {
            Some("SUCCESS" | "NEUTRAL" | "SKIPPED") => checks.0 += 1,
            None | Some("PENDING" | "EXPECTED") => checks.2 += 1,
            Some(_) => checks.1 += 1,
        }
    }
    checks
}

#[derive(Debug, Deserialize)]
struct Author {
    login: String,
}

fn name(author: Option<&Author>) -> String {
    author.map_or_else(|| "someone".into(), |author| author.login.clone())
}

fn parse(answer: &str) -> Result<Found, serde_json::Error> {
    let view: View = serde_json::from_str(answer)?;
    let reviews = view.reviews;
    let said = reviews.iter().chain(&view.comments);
    let comments = said
        .filter(|said| !said.body.trim().is_empty())
        .map(|said| Comment {
            author: name(said.author.as_ref()),
            path: None,
            line: None,
            text: said.body.clone(),
        });
    let mut found = Found {
        pull: Pull {
            number: view.number,
            title: view.title,
            url: view.url,
            head: view.head_ref_oid.clone(),
            body: view.body,
            comments: comments.collect(),
            is_draft: view.is_draft,
            has_conflicts: view.mergeable == "CONFLICTING",
            is_merged: false,
            checks: checks(view.status_check_rollup.as_deref()),
            reviews: Vec::new(),
            viewer: None,
        },
        base: view.base_ref_name,
        branch: view.head_ref_name,
        head: view.head_ref_oid,
    };
    hear(&mut found.pull, &reviews);
    Ok(found)
}

/// One object of JSON a line.
fn parse_lines(answer: &str) -> Result<Vec<Comment>, serde_json::Error> {
    let lines = answer.lines().filter(|line| !line.trim().is_empty());
    lines
        .map(|line| {
            let value: Value = serde_json::from_str(line)?;
            let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
            // An outdated comment only has the line it was made on.
            let line = value["line"].as_u64().or(value["original_line"].as_u64());
            Ok(Comment {
                author: text(&value["user"]["login"]),
                path: value["path"].as_str().map(PathBuf::from),
                line: line.and_then(|line| u32::try_from(line).ok()),
                text: text(&value["body"]),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_or_a_dismissal_changes_where_a_reviewer_stands_only_as_github_does() {
        let view = r#"{"number":7,"title":"Add","url":"u","baseRefName":"main",
            "headRefName":"add","headRefOid":"abc","reviews":[
            {"author":{"login":"a"},"state":"APPROVED","commit":{"oid":"old"}},
            {"author":{"login":"a"},"state":"COMMENTED","commit":{"oid":"abc"}},
            {"author":{"login":"b"},"state":"CHANGES_REQUESTED"},
            {"author":{"login":"b"},"state":"DISMISSED"}]}"#;
        let reviews = parse(view).unwrap().pull.reviews;
        let approved = GivenReview {
            author: "a".into(),
            state: ReviewState::Approved,
            is_outdated: true,
        };
        assert_eq!(reviews, [approved]);
    }

    #[test]
    fn the_answers_of_gh_are_understood() {
        let view = r#"{"number":7,"title":"Add","body":"Why","url":"https://github.com/o/r/pull/7",
            "baseRefName":"main","headRefName":"add","headRefOid":"abc",
            "comments":[{"author":{"login":"a"},"body":"Looks fine"}],
            "reviews":[{"author":null,"body":""},{"author":{"login":"b"},"body":"One thing"}]}"#;
        let found = parse(view).unwrap();
        assert_eq!((found.base.as_str(), found.pull.number), ("main", 7));
        let authors: Vec<_> = found.pull.comments.iter().map(|it| &*it.author).collect();
        assert_eq!(authors, ["b", "a"]);
        assert_eq!(host(&found.pull.url).as_deref(), Some("github.com"));

        let lines = r#"{"user":{"login":"c"},"path":"src/a.rs","line":null,"original_line":4,"body":"Here"}
"#;
        let lines = parse_lines(lines).unwrap();
        assert_eq!(lines[0].path.as_deref(), Some(Path::new("src/a.rs")));
        assert_eq!(lines[0].line, Some(4));
    }
}
