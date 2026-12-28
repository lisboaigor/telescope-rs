//! Addresses of commits and files on the site of the repository.

use std::path::{Path, PathBuf};

use super::log::first_line;
use super::{GitError, command};

/// What to see on the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// A commit, by its hash.
    Commit(String),
    /// A file, relative to the root, at a commit or as in the last one, and a line from 1.
    File(PathBuf, Option<String>, Option<u32>),
}

/// The remote of the repository: the one that `git clone` names, or the first.
pub(super) fn remote(root: &Path) -> Option<String> {
    let remotes = super::output(command(root).arg("remote")).ok()?;
    let mut names = remotes.lines();
    let cloned = remotes.lines().find(|&name| name == "origin");
    cloned.or_else(|| names.next()).map(str::to_owned)
}

/// Address of the page. It only builds the text: nothing is asked to the network.
///
/// # Errors
///
/// [`GitError::Refused`] without a remote, or if its address is not of a site.
pub fn link(root: &Path, page: &Page) -> Result<String, GitError> {
    let ask = |arguments: &[&str]| first_line(command(root).args(arguments));
    let remote =
        remote(root).ok_or_else(|| GitError::Refused("the repository has no remote".into()))?;
    let address = ask(&["config", "--get", &format!("remote.{remote}.url")])?;
    let (host, project) = parse_remote(&address)
        .ok_or_else(|| GitError::Refused(format!("the remote {remote} is not on a site")))?;
    let site = Site::of(&host);
    let base = format!("https://{host}/{project}");
    Ok(match page {
        Page::Commit(hash) => match site {
            Site::GitLab => format!("{base}/-/commit/{hash}"),
            Site::Bitbucket => format!("{base}/commits/{hash}"),
            Site::GitHub => format!("{base}/commit/{hash}"),
        },
        Page::File(path, hash, line) => {
            let hash = match hash {
                Some(hash) => hash.clone(),
                None => ask(&["rev-parse", "HEAD"])?,
            };
            // The root may be a folder of the repository.
            let prefix = ask(&["rev-parse", "--show-prefix"])?;
            let path = encode(&format!("{prefix}{}", path.display()));
            let (folder, anchor) = match site {
                Site::GitLab => ("-/blob", "L"),
                Site::Bitbucket => ("src", "lines-"),
                Site::GitHub => ("blob", "L"),
            };
            let line = line.map_or_else(String::new, |line| format!("#{anchor}{line}"));
            format!("{base}/{folder}/{hash}/{path}{line}")
        }
    })
}

/// How a site writes its addresses. Most of the others follow GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Site {
    GitHub,
    GitLab,
    Bitbucket,
}

impl Site {
    fn of(host: &str) -> Self {
        if host.contains("gitlab") {
            Self::GitLab
        } else if host.contains("bitbucket") {
            Self::Bitbucket
        } else {
            Self::GitHub
        }
    }
}

/// Host and path of `git@host:a/b.git`, `ssh://git@host:22/a/b` and `https://user:key@host/a/b`,
/// without the user and the key. `None` if it is a folder of the machine.
fn parse_remote(address: &str) -> Option<(String, String)> {
    let (host, path) = match address.split_once("://") {
        Some(("https" | "http" | "ssh" | "git", rest)) => {
            let (host, path) = rest.split_once('/')?;
            let host = host.rsplit('@').next()?;
            (host.split(':').next()?, path)
        }
        Some(_) => return None,
        None => {
            let (host, path) = address.split_once(':')?;
            (host.rsplit('@').next()?, path)
        }
    };
    let is_name = |char: char| char.is_ascii_alphanumeric() || matches!(char, '.' | '-');
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let is_site = host.contains('.') && host.chars().all(is_name) && !path.is_empty();
    is_site.then(|| (host.to_owned(), encode(path)))
}

/// Everything that is not a letter, a digit or `-._~/` in the form that addresses accept.
fn encode(path: &str) -> String {
    let encode = |byte: u8| match byte {
        b'-' | b'.' | b'_' | b'~' | b'/' => char::from(byte).to_string(),
        _ if byte.is_ascii_alphanumeric() => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    path.bytes().map(encode).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remotes_become_sites_without_the_key() {
        for (address, expected) in [
            ("git@github.com:a/b.git", Some("github.com a/b")),
            (
                "https://user:key@gitlab.org.br/g/s/p.git",
                Some("gitlab.org.br g/s/p"),
            ),
            ("ssh://git@host.com:2222/a/b/", Some("host.com a/b")),
            ("https://host.com/a b", Some("host.com a%20b")),
            ("/home/me/repository", None),
            ("file:///home/me/repository", None),
            ("https://ho$t.com/a", None),
        ] {
            let found = parse_remote(address).map(|(host, path)| format!("{host} {path}"));
            assert_eq!(found.as_deref(), expected, "{address}");
        }
    }
}
