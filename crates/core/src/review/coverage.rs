//! Which new lines no test ran, from the report that the build of the project writes: LCOV or
//! Cobertura. The report is only read.

use crate::model::Coverage;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Lines of a file, and whether each one ran.
type Lines = BTreeMap<u32, bool>;

/// Names the usual tools give their reports.
const NAMES: [&str; 4] = [
    "lcov.info",
    "coverage.cobertura.xml",
    "cobertura.xml",
    "cobertura-coverage.xml",
];
/// How far below the root a report is looked for.
const DEPTH: usize = 5;

/// Reads `report`, or the newest one found under `root`, and tells the `new_lines` that no test
/// ran. `None` without a report that says something about them.
#[must_use]
pub fn read(
    root: &Path,
    report: Option<&Path>,
    new_lines: &[(PathBuf, BTreeSet<u32>)],
) -> Option<Coverage> {
    let report = match report {
        Some(report) => root.join(report),
        None => newest(root)?,
    };
    let text = std::fs::read_to_string(&report).ok()?;
    let files = if text.trim_start().starts_with('<') {
        cobertura(&text)
    } else {
        lcov(&text)
    };
    let written = modified(&report);
    let mut coverage = Coverage {
        report: report.strip_prefix(root).unwrap_or(&report).to_path_buf(),
        ..Coverage::default()
    };
    for (path, new) in new_lines {
        // Reports name files from their own folder, or with the whole path.
        let found = files.iter().find(|(name, _)| {
            name.ends_with(path) || path.ends_with(name) && name.components().count() > 1
        });
        let Some((_, lines)) = found else {
            continue;
        };
        coverage.is_stale |= written < modified(&root.join(path));
        let measured = new
            .iter()
            .filter_map(|line| Some((*line, *lines.get(line)?)));
        let mut missed = Vec::new();
        for (line, ran) in measured {
            coverage.measured += 1;
            if !ran {
                missed.push(line);
            }
        }
        if !missed.is_empty() {
            coverage.missed.push((path.clone(), missed));
        }
    }
    (coverage.measured > 0).then_some(coverage)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|data| data.modified())
        .ok()
}

fn newest(root: &Path) -> Option<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0)];
    while let Some((folder, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_folder && depth < DEPTH && ![".git", "node_modules"].contains(&name.as_str()) {
                pending.push((entry.path(), depth + 1));
            } else if NAMES.contains(&name.as_str()) {
                found.push(entry.path());
            }
        }
    }
    found.into_iter().max_by_key(|path| modified(path))
}

/// `SF:file` and then `DA:line,hits`.
fn lcov(text: &str) -> BTreeMap<PathBuf, Lines> {
    let mut files: BTreeMap<PathBuf, Lines> = BTreeMap::new();
    let mut file = PathBuf::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("SF:") {
            file = PathBuf::from(name.replace('\\', "/"));
        } else if let Some(data) = line.strip_prefix("DA:") {
            let mut fields = data.split(',');
            let number = fields.next().and_then(|n| n.parse().ok());
            if let (Some(number), Some(hits)) = (number, fields.next()) {
                *files
                    .entry(file.clone())
                    .or_default()
                    .entry(number)
                    .or_default() |= hits != "0";
            }
        }
    }
    files
}

/// `<class filename="…">` and then `<line number="…" hits="…">`.
fn cobertura(text: &str) -> BTreeMap<PathBuf, Lines> {
    let mut files: BTreeMap<PathBuf, Lines> = BTreeMap::new();
    let mut file = PathBuf::new();
    for tag in text.split('<') {
        if tag.starts_with("class ") {
            if let Some(name) = attribute(tag, "filename") {
                file = PathBuf::from(name.replace('\\', "/"));
            }
        } else if tag.starts_with("line ")
            && let Some(number) = attribute(tag, "number").and_then(|n| n.parse().ok())
            && let Some(hits) = attribute(tag, "hits")
        {
            *files
                .entry(file.clone())
                .or_default()
                .entry(number)
                .or_default() |= hits != "0";
        }
    }
    files
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    rest.split_once('"').map(|(value, _)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_formats_say_which_lines_ran() {
        let lcov = lcov("SF:src/a.rs\nDA:1,3\nDA:2,0\nend_of_record\n");
        let xml = cobertura(
            "<class name=\"A\" filename=\"src\\a.rs\"><line number=\"1\" hits=\"3\"/>\
             <line number=\"2\" hits=\"0\"/></class>",
        );
        assert_eq!(lcov, xml);
        assert_eq!(lcov[Path::new("src/a.rs")].get(&2), Some(&false));
    }
}
