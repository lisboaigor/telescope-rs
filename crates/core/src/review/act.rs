//! What changes a pull request: a review of it, or its merge. It is only done with what was read:
//! the files on the disk must be at its last commit.

use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use super::pull::{self, PullError, run};
use crate::git;

/// Why nothing was done.
#[derive(Debug, thiserror::Error)]
pub enum ActError {
    /// `gh` did not run or refused.
    #[error(transparent)]
    Pull(#[from] PullError),
    /// Its address does not say where it is.
    #[error("not the address of a pull request: {0}")]
    Address(String),
    /// The pull request has commits that were not read.
    #[error("it has new commits since you read it: open it again")]
    Moved,
    /// The files on the disk are not the ones of the pull request.
    #[error("what is here is not its last commit")]
    NotRead,
    /// It was closed or merged.
    #[error("it is not open any more")]
    Closed,
}

/// What a review says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// It can go in.
    Approve,
    /// It cannot go in as it is.
    RequestChanges,
    /// Neither one.
    Comment,
}

/// How a pull request goes into its base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// With a commit of merge.
    Merge,
    /// As one commit.
    Squash,
    /// Its commits, on top of the base.
    Rebase,
}

/// Something to do with a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Review it.
    Review {
        /// What the review says.
        verdict: Verdict,
        /// Message; only an approval may have none.
        message: String,
    },
    /// Put it into its base.
    Merge(Method),
}

/// How a pull request stands, for who is about to merge it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Standing {
    /// Branch it goes into.
    pub base: String,
    /// It is still open.
    pub is_open: bool,
    /// It is not ready to be reviewed.
    pub is_draft: bool,
    /// It cannot be merged without solving conflicts.
    pub has_conflicts: bool,
    /// What the reviews add up to, as GitHub says it; empty when the branch asks for none.
    pub decision: String,
    /// Checks that passed, failed and are not done.
    pub checks: (u32, u32, u32),
    /// The ways of merging that the repository allows.
    pub methods: Vec<Method>,
}

/// Where a pull request is, from the address of its page.
#[derive(Debug, PartialEq, Eq)]
struct Address<'a> {
    host: &'a str,
    /// `owner/name`.
    repository: &'a str,
    number: &'a str,
}

impl<'a> Address<'a> {
    fn parse(url: &'a str) -> Result<Self, ActError> {
        let parts = || {
            let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
            let (repository, number) = path.split_once("/pull/")?;
            let is_number = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
            let is_whole = !host.is_empty() && repository.matches('/').count() == 1;
            (is_number && is_whole).then_some(Self {
                host,
                repository,
                number,
            })
        };
        parts().ok_or_else(|| ActError::Address(url.to_owned()))
    }

    /// As `--repo` takes it.
    fn repo(&self) -> String {
        format!("{}/{}", self.host, self.repository)
    }
}

/// How the pull request at `url` stands now. `root` is where `gh` runs.
///
/// # Errors
///
/// See [`ActError`].
pub fn standing(root: &Path, url: &str) -> Result<Standing, ActError> {
    let address = Address::parse(url)?;
    let repo = address.repo();
    let fields = "state,isDraft,baseRefName,mergeable,reviewDecision,statusCheckRollup";
    let view = [
        "pr",
        "view",
        address.number,
        "--repo",
        &repo,
        "--json",
        fields,
    ];
    let view = run(root, &view)?;
    let fields = "mergeCommitAllowed,squashMergeAllowed,rebaseMergeAllowed";
    let allowed = run(root, &["repo", "view", &repo, "--json", fields])?;
    Ok(parse_standing(&view, &allowed).map_err(PullError::from)?)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    state: String,
    is_draft: bool,
    base_ref_name: String,
    mergeable: String,
    review_decision: Option<String>,
    status_check_rollup: Option<Vec<Value>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Allowed {
    merge_commit_allowed: bool,
    squash_merge_allowed: bool,
    rebase_merge_allowed: bool,
}

fn parse_standing(view: &str, allowed: &str) -> Result<Standing, serde_json::Error> {
    let view: View = serde_json::from_str(view)?;
    let allowed: Allowed = serde_json::from_str(allowed)?;
    let checks = pull::checks(view.status_check_rollup.as_deref());
    let methods = [
        (allowed.squash_merge_allowed, Method::Squash),
        (allowed.merge_commit_allowed, Method::Merge),
        (allowed.rebase_merge_allowed, Method::Rebase),
    ];
    Ok(Standing {
        base: view.base_ref_name,
        is_open: view.state == "OPEN",
        is_draft: view.is_draft,
        has_conflicts: view.mergeable == "CONFLICTING",
        decision: view.review_decision.unwrap_or_default(),
        checks,
        methods: methods
            .into_iter()
            .filter_map(|(is_allowed, method)| is_allowed.then_some(method))
            .collect(),
    })
}

/// Does it with the pull request at `url`, of which `head` was read in `root`.
///
/// # Errors
///
/// See [`ActError`]; then nothing was changed.
pub fn act(root: &Path, url: &str, head: &str, act: &Act) -> Result<(), ActError> {
    let address = Address::parse(url)?;
    if !git::head(root).is_ok_and(|(here, _)| here == head) {
        return Err(ActError::NotRead);
    }
    let repo = address.repo();
    let fields = "headRefOid,state";
    let view = [
        "pr",
        "view",
        address.number,
        "--repo",
        &repo,
        "--json",
        fields,
    ];
    let view: Value = serde_json::from_str(&run(root, &view)?).map_err(PullError::from)?;
    if view["state"] != "OPEN" {
        return Err(ActError::Closed);
    }
    if view["headRefOid"] != head {
        return Err(ActError::Moved);
    }
    match act {
        Act::Review { verdict, message } => {
            let path = format!(
                "repos/{}/pulls/{}/reviews",
                address.repository, address.number
            );
            let event = match verdict {
                Verdict::Approve => "APPROVE",
                Verdict::RequestChanges => "REQUEST_CHANGES",
                Verdict::Comment => "COMMENT",
            };
            let commit = format!("commit_id={head}");
            let event = format!("event={event}");
            // `-f` takes the text as it is; with `-F`, one that starts with `@` would be a file.
            let body = format!("body={message}");
            run(
                root,
                &[
                    "api",
                    "--method",
                    "POST",
                    "--hostname",
                    address.host,
                    &path,
                    "-f",
                    &commit,
                    "-f",
                    &event,
                    "-f",
                    &body,
                ],
            )?;
        }
        Act::Merge(method) => {
            let way = match method {
                Method::Merge => "--merge",
                Method::Squash => "--squash",
                Method::Rebase => "--rebase",
            };
            let merge = ["pr", "merge", address.number, "--repo", &repo, way];
            let mut merge = merge.to_vec();
            merge.extend(["--match-head-commit", head]);
            run(root, &merge)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_says_where_it_is() {
        let address = Address::parse("https://github.com/o/r/pull/7");
        let address = address.map(|it| (it.repo(), it.number.to_owned()));
        assert_eq!(address.ok(), Some(("github.com/o/r".into(), "7".into())));
        for wrong in [
            "https://github.com/o/r/issues/7",
            "o/r/pull/7",
            "https://x/o/r/pull/a",
        ] {
            assert!(Address::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn how_it_stands_is_understood() {
        let view = r#"{"state":"OPEN","isDraft":false,"baseRefName":"main","mergeable":"CONFLICTING",
            "reviewDecision":null,"statusCheckRollup":[{"conclusion":"SUCCESS"},
            {"conclusion":"","status":"IN_PROGRESS"},{"state":"FAILURE"}]}"#;
        let allowed =
            r#"{"mergeCommitAllowed":false,"squashMergeAllowed":true,"rebaseMergeAllowed":true}"#;
        let standing = parse_standing(view, allowed);
        let standing = standing.map(|it| (it.checks, it.has_conflicts, it.methods));
        let methods = vec![Method::Squash, Method::Rebase];
        assert_eq!(standing.ok(), Some(((1, 1, 1), true, methods)));
    }
}
