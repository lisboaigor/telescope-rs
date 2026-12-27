//! What is on the disk and was not committed.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::{GitError, Patch, PatchKind, PatchLine, command, output, parse_diff, patch_options};

/// A group of lines that is not as in the last commit. Lines count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hunk {
    /// First line and how many, in the last commit.
    pub before: (u32, u32),
    /// First line and how many, on the disk. With none, the line above what was removed.
    pub after: (u32, u32),
}

/// `git` for what compares with the disk. Reading a file would run the filters that the
/// configuration **of the repository** names: they are turned off. Those of the user stay.
pub(super) fn reading_disk(root: &Path) -> Command {
    let mut list = command(root);
    list.args(["config", "--local", "--includes", "--name-only", "-z"]);
    list.args([
        "--get-regexp",
        r"^filter\..*\.(clean|smudge|process|required)$",
    ]);
    // Without any it answers with an error.
    let names = output(&mut list).unwrap_or_default();
    let names: Vec<&str> = names.split('\0').filter(|name| !name.is_empty()).collect();

    let mut command = command(root);
    // Otherwise a comparison may write what it learned to the index.
    command.args(["-c", "diff.autoRefreshIndex=false"]);
    command.env("GIT_CONFIG_COUNT", names.len().to_string());
    for (index, name) in names.iter().enumerate() {
        let value = if name.ends_with(".required") {
            "false"
        } else {
            ""
        };
        command.env(format!("GIT_CONFIG_KEY_{index}"), name);
        command.env(format!("GIT_CONFIG_VALUE_{index}"), value);
    }
    command
}

/// Everything that is not committed: staged, not staged and files git does not know.
///
/// # Errors
///
/// See [`GitError`].
pub fn changes(root: &Path) -> Result<Patch, GitError> {
    let mut command = reading_disk(root);
    command
        .arg("diff")
        .args(patch_options())
        .args(["HEAD", "--"]);
    let (mut lines, is_cut) = parse_diff(&output(&mut command)?, super::MAX_LINES);

    let mut command = self::command(root);
    command.args(["ls-files", "--others", "--exclude-standard", "-z"]);
    let unknown = output(&mut command)?;
    for path in unknown.split('\0').filter(|path| !path.is_empty()) {
        for (kind, text) in [
            (PatchKind::File, path),
            (PatchKind::Note, "new file, not tracked"),
        ] {
            lines.push(PatchLine {
                kind,
                text: text.to_owned(),
                number: None,
            });
        }
    }
    Ok(Patch {
        commit: None,
        body: String::new(),
        lines,
        is_cut,
    })
}

/// Where the file on the disk is not as in the last commit. A file git does not know has none.
///
/// # Errors
///
/// See [`GitError`].
pub fn hunks(root: &Path, path: &Path) -> Result<Vec<Hunk>, GitError> {
    let mut command = reading_disk(root);
    command.arg("diff").args(patch_options());
    command.args(["--unified=0", "HEAD", "--"]).arg(path);
    let output = output(&mut command)?;
    Ok(output.lines().filter_map(parse_hunk).collect())
}

/// `@@ -5,2 +7,3 @@`. A count of 1 is left out.
fn parse_hunk(line: &str) -> Option<Hunk> {
    let mut parts = line.strip_prefix("@@ -")?.split(' ');
    let range = |text: &str| {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    Some(Hunk {
        before: range(parts.next()?)?,
        after: range(parts.next()?.strip_prefix('+')?)?,
    })
}

/// The line of the last commit that is on `line` of the disk now. `None` if it is new.
#[must_use]
pub fn committed_line(hunks: &[Hunk], line: u32) -> Option<u32> {
    let mut shift = 0;
    for hunk in hunks {
        let (start, count) = hunk.after;
        // Without lines, `start` is the one above.
        let first = if count == 0 { start + 1 } else { start };
        if line < first {
            break;
        }
        if line < first + count {
            return None;
        }
        shift += i64::from(hunk.before.1) - i64::from(count);
    }
    u32::try_from(i64::from(line) + shift).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_followed_through_the_changes() {
        let text = "@@ -2,0 +3,2 @@ x\n+a\n+b\n@@ -5 +7 @@\n@@ -9,3 +10,0 @@\n";
        let hunks: Vec<_> = text.lines().filter_map(parse_hunk).collect();
        assert_eq!(hunks.len(), 3);
        assert_eq!(hunks[1].after, (7, 1));
        let lines = [1, 2, 3, 4, 5, 6, 7, 8, 10, 11].map(|line| committed_line(&hunks, line));
        let expected = [
            Some(1),
            Some(2),
            None,
            None,
            Some(3),
            Some(4),
            None,
            Some(6),
            Some(8),
            Some(12),
        ];
        assert_eq!(lines, expected);
    }
}
