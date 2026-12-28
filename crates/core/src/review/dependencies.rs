//! The packages that a change asks for and that the project did not have.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::name_of;
use super::signal;
use crate::git::{self, PatchKind, PatchLine};
use crate::model::{Signal, SignalKind};

/// Each new package, once, where it is asked for first.
pub(super) fn new(root: &Path, since: &str, lines: &[PatchLine]) -> Vec<Signal> {
    let mut path = PathBuf::new();
    let mut asked: BTreeMap<&str, Signal> = BTreeMap::new();
    for line in lines {
        match line.kind {
            PatchKind::File => path = PathBuf::from(&line.text),
            PatchKind::Added => {
                if let Some(name) = package(&path, &line.text) {
                    asked.entry(name).or_insert_with(|| {
                        let kind = SignalKind::NewDependency;
                        signal(kind, &path, line.number, name.to_owned())
                    });
                }
            }
            _ => {}
        }
    }
    if asked.is_empty() {
        return Vec::new();
    }
    // Another version, or another part of the project that already had it.
    let mut manifests = git::files_at(root, since).unwrap_or_default();
    manifests.retain(|path| is_manifest(&name_of(path)));
    let lines = git::lines_of(root, since, &manifests).unwrap_or_default();
    let known: BTreeSet<&str> = lines
        .iter()
        .filter_map(|(path, line)| package(path, line))
        .collect();
    asked
        .into_iter()
        .filter(|(name, _)| !known.contains(name))
        .map(|(_, signal)| signal)
        .collect()
}

/// Whether [`package`] reads files with this name.
fn is_manifest(name: &str) -> bool {
    name.ends_with("proj")
        || matches!(
            name,
            "Directory.Packages.props"
                | "package.json"
                | "composer.json"
                | "Cargo.toml"
                | "requirements.txt"
                | "go.mod"
        )
}

/// The package that a line of a manifest asks for.
fn package<'a>(path: &Path, line: &'a str) -> Option<&'a str> {
    let text = line.trim();
    let name = name_of(path);
    if name.ends_with("proj") || name == "Directory.Packages.props" {
        let is_package = ["<PackageReference ", "<PackageVersion "]
            .iter()
            .any(|start| text.contains(start));
        let (_, rest) = text.split_once("Include=\"").filter(|_| is_package)?;
        return Some(rest.split_once('"')?.0);
    }
    match name.as_str() {
        // `"name": "^1.0.0"`
        "package.json" | "composer.json" => {
            let (key, value) = text.split_once(':')?;
            let key = key.trim().strip_prefix('"')?.strip_suffix('"')?;
            let value = value.trim().trim_start_matches('"');
            (key != "version" && value.starts_with(['^', '~'])).then_some(key)
        }
        "Cargo.toml" => {
            let (key, value) = text.split_once('=')?;
            let (key, value) = (key.trim(), value.trim());
            let is_field = ["version", "rust-version", "edition", "path", "name"].contains(&key);
            let is_version = value
                .strip_prefix('"')
                .is_some_and(|value| value.starts_with(|first: char| first.is_ascii_digit()));
            let is_table =
                value.starts_with('{') && value.contains("version") && !value.contains("path");
            // One that the workspace has is told where the workspace asks for it.
            (!is_field && (is_version || is_table)).then_some(key)
        }
        "requirements.txt" => {
            let end = |letter: char| "=<>~![; ".contains(letter);
            let name = text.split(end).next()?;
            (!name.is_empty() && !text.starts_with(['#', '-'])).then_some(name)
        }
        "go.mod" if !text.starts_with("go ") && !text.starts_with("//") => {
            let text = text.strip_prefix("require ").unwrap_or(text);
            let (name, version) = text.split_once(' ')?;
            version.starts_with('v').then_some(name)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_are_read_by_name() {
        for (path, line, name) in [
            ("a/x.csproj", "<PackageReference Include=\"A.B\" />", "A.B"),
            ("package.json", "\"left-pad\": \"^1.3.0\",", "left-pad"),
            ("Cargo.toml", "serde = \"1\"", "serde"),
            ("Cargo.toml", "clap = { version = \"4\" }", "clap"),
            ("requirements.txt", "flask==2.0", "flask"),
            ("go.mod", "\tgithub.com/a/b v1.2.0", "github.com/a/b"),
        ] {
            assert_eq!(package(Path::new(path), line), Some(name), "{line}");
        }
        for (path, line) in [
            ("package.json", "\"version\": \"1.2.0\","),
            ("Cargo.toml", "version = \"0.1.0\""),
            (
                "Cargo.toml",
                "own = { path = \"own\", version = \"0.1.0\" }",
            ),
            ("x.csproj", "<ProjectReference Include=\"..\\A.csproj\" />"),
        ] {
            assert_eq!(package(Path::new(path), line), None, "{line}");
        }
    }
}
