//! The stretches of a change, each with a stamp of what it says, so that what was read stays
//! read while the rest of its file changes.

use std::ops::Range;
use std::path::PathBuf;

use crate::git::{PatchKind, PatchLine};

/// A stretch of changes of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The file, relative to the root.
    pub path: PathBuf,
    /// Its rows in the patch, the header of the stretch included.
    pub rows: Range<usize>,
    /// Of the lines it adds and removes: it does not change when they only move.
    pub stamp: u64,
    /// How many lines it adds.
    pub added: u32,
    /// How many it takes away.
    pub removed: u32,
}

/// The stretches of a patch, in its order. A file without any, as a binary one, has none.
#[must_use]
pub fn parts(lines: &[PatchLine]) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut path = PathBuf::new();
    let mut start = None;
    for (index, line) in lines.iter().enumerate() {
        match line.kind {
            PatchKind::File | PatchKind::Hunk => {
                parts.extend(
                    start
                        .take()
                        .and_then(|start| part(lines, &path, start..index)),
                );
                if line.kind == PatchKind::File {
                    path = PathBuf::from(&line.text);
                } else {
                    start = Some(index);
                }
            }
            // A new file that git does not know comes without headers of stretches.
            PatchKind::Added if start.is_none() => start = Some(index),
            _ => {}
        }
    }
    parts.extend(start.and_then(|start| part(lines, &path, start..lines.len())));
    parts
}

fn part(lines: &[PatchLine], path: &std::path::Path, rows: Range<usize>) -> Option<Part> {
    let mut hash = fnv(0xcbf2_9ce4_8422_2325, path.to_string_lossy().as_bytes());
    let (mut added, mut removed, mut changes) = (0, 0, false);
    for line in &lines[rows.clone()] {
        let sign = match line.kind {
            PatchKind::Added => b"+",
            PatchKind::Removed => b"-",
            _ => continue,
        };
        added += u32::from(line.kind == PatchKind::Added);
        removed += u32::from(line.kind == PatchKind::Removed);
        changes = true;
        hash = fnv(fnv(fnv(hash, sign), line.text.as_bytes()), b"\n");
    }
    changes.then(|| Part {
        path: path.to_path_buf(),
        rows,
        stamp: hash,
        added,
        removed,
    })
}

/// FNV-1a, going on from `hash`.
fn fnv(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: PatchKind, text: &str) -> PatchLine {
        PatchLine {
            kind,
            text: text.to_owned(),
            number: None,
        }
    }

    #[test]
    fn a_stretch_keeps_its_stamp_when_another_one_appears() {
        let mut lines = vec![
            line(PatchKind::File, "a.rs"),
            line(PatchKind::Hunk, "@@ -1 +1 @@"),
            line(PatchKind::Added, "one"),
        ];
        let before = parts(&lines);
        lines.push(line(PatchKind::Hunk, "@@ -9 +9 @@"));
        lines.push(line(PatchKind::Removed, "two"));
        let after = parts(&lines);
        assert_eq!(after.len(), 2);
        assert_eq!(before[0].stamp, after[0].stamp);
        assert_ne!(after[0].stamp, after[1].stamp);
    }
}
