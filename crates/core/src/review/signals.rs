//! Things in the new lines that a person should look at before anything else: what is often
//! wrong in code written in a hurry, by people or by assistants. Each one is a clue, found by
//! the text alone, not a verdict.

use crate::model::{Signal, SignalKind};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::order::is_test;
use crate::git::{PatchKind, PatchLine};

/// How many of one kind are told in one file.
const PER_FILE: usize = 3;

/// The signals of a patch, the most serious first.
#[must_use]
pub fn find(lines: &[PatchLine], deleted: &BTreeSet<PathBuf>) -> Vec<Signal> {
    let mut found: Vec<Signal> = deleted
        .iter()
        .filter(|path| is_test(path))
        .map(|path| signal(SignalKind::TestDeleted, path, None, String::new()))
        .collect();
    let mut path = PathBuf::new();
    let (mut added, mut removed) = (0_usize, 0_usize);
    let mut removed_lines = BTreeSet::new();
    let end = |path: &Path, added: usize, removed: usize, found: &mut Vec<Signal>| {
        if removed > added && !deleted.contains(path) {
            let text = format!("{removed} assertions removed, {added} added");
            found.push(signal(SignalKind::FewerChecks, path, None, text));
        }
    };
    for line in lines {
        match line.kind {
            PatchKind::File => {
                end(&path, added, removed, &mut found);
                path = PathBuf::from(&line.text);
                (added, removed) = (0, 0);
                removed_lines.clear();
                if is_pipeline(&path) {
                    let kind = SignalKind::Pipeline;
                    found.push(signal(kind, &path, None, String::new()));
                }
            }
            PatchKind::Hunk => removed_lines.clear(),
            PatchKind::Removed => {
                removed += usize::from(is_assertion(&line.text));
                removed_lines.insert(line.text.trim().to_owned());
            }
            PatchKind::Added => {
                added += usize::from(is_assertion(&line.text));
                // A line that only moved, or changed its indentation, brings nothing.
                if removed_lines.contains(line.text.trim()) {
                    continue;
                }
                for kind in of_line(&path, &line.text) {
                    let same = found.iter().filter(|s| s.kind == kind && s.path == path);
                    if same.count() < PER_FILE {
                        let text = line.text.trim().chars().take(80).collect();
                        found.push(signal(kind, &path, line.number, text));
                    }
                }
            }
            _ => {}
        }
    }
    end(&path, added, removed, &mut found);
    found.sort_by_key(|signal| signal.kind);
    found
}

fn signal(kind: SignalKind, path: &Path, line: Option<u32>, text: String) -> Signal {
    Signal {
        kind,
        path: path.to_path_buf(),
        line,
        text,
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn is_pipeline(path: &Path) -> bool {
    let name = name_of(path);
    path.starts_with(".github/workflows")
        || path.starts_with(".github/actions")
        || matches!(
            name.as_str(),
            "Dockerfile" | ".gitlab-ci.yml" | "azure-pipelines.yml" | "Jenkinsfile"
        )
}

fn is_assertion(line: &str) -> bool {
    let line = line.trim_start();
    !line.starts_with("//")
        && [
            "assert",
            "Assert.",
            "expect(",
            ".Should()",
            ".should(",
            "verify(",
        ]
        .iter()
        .any(|sign| line.contains(sign))
}

/// Whether the name is of a file of code, also of a language that nobody described.
pub(super) fn is_code(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    matches!(
        &*extension,
        "rs" | "cs"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "vue"
            | "py"
            | "go"
            | "java"
            | "kt"
            | "php"
            | "rb"
            | "swift"
            | "c"
            | "cpp"
            | "h"
    )
}

/// What one new line says.
fn of_line(path: &Path, line: &str) -> Vec<SignalKind> {
    let text = line.trim();
    let has = |signs: &[&str]| signs.iter().any(|sign| text.contains(sign));
    let starts = |signs: &[&str]| signs.iter().any(|sign| text.starts_with(sign));
    let code = is_code(path);
    let mut kinds = Vec::new();
    if is_secret(text) {
        kinds.push(SignalKind::Secret);
    }
    if is_new_dependency(path, text) {
        kinds.push(SignalKind::NewDependency);
    }
    if !code {
        return kinds;
    }
    let skips = starts(&[
        "#[ignore",
        "[Ignore",
        "@Disabled",
        "@Ignore",
        "@pytest.mark.skip",
    ]) || has(&[
        "Skip = \"",
        "Skip=\"",
        "it.skip(",
        "test.skip(",
        "describe.skip(",
        "t.Skip(",
    ]) || starts(&["xit(", "xdescribe("]);
    if skips {
        kinds.push(SignalKind::TestSkipped);
    }
    if starts(&[
        "#[allow(",
        "#![allow(",
        "#pragma warning disable",
        "[SuppressMessage",
    ]) || has(&[
        "eslint-disable",
        "@ts-ignore",
        "@ts-nocheck",
        "# noqa",
        "# type: ignore",
    ]) || has(&[
        "@SuppressWarnings",
        "phpstan-ignore",
        "rubocop:disable",
        "//nolint",
    ]) {
        kinds.push(SignalKind::CheckSilenced);
    }
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.contains("catch{}")
        || compact.contains("){}") && compact.contains("catch(")
        || compact == "except:pass"
        || compact.contains(".catch(()=>{})")
        || compact.starts_with("let_=") && !is_test(path)
    {
        kinds.push(SignalKind::ErrorSwallowed);
    }
    if has(&[
        "TODO",
        "FIXME",
        "todo!(",
        "unimplemented!(",
        "NotImplementedException",
    ]) || has(&["NotImplementedError"])
    {
        kinds.push(SignalKind::Unfinished);
    }
    kinds
}

/// A name that says it is secret, given a long enough text; or the shape of a known key.
fn is_secret(text: &str) -> bool {
    if [
        "-----BEGIN RSA PRIVATE KEY",
        "-----BEGIN PRIVATE KEY",
        "AKIA",
    ]
    .iter()
    .any(|sign| text.contains(sign))
        || text.contains("ghp_")
        || text.contains("sk-ant-")
    {
        return true;
    }
    let lower = text.to_lowercase();
    let names = [
        "password", "passwd", "secret", "apikey", "api_key", "token", "pwd=",
    ];
    let Some(at) = names.iter().filter_map(|name| lower.find(name)).min() else {
        return false;
    };
    let rest = &text[at.min(text.len())..];
    let Some((_, value)) = rest.split_once(['=', ':']) else {
        return false;
    };
    let value = value.trim_start_matches([' ', '=', '>']);
    let Some(quoted) = value.strip_prefix(['"', '\'']) else {
        return false;
    };
    let value = quoted.split(['"', '\'']).next().unwrap_or_default();
    value.len() >= 8
        && !value.contains([' ', '{', '$', '<', '*', '.', '/'])
        && value.chars().any(|c| c.is_ascii_digit())
}

/// A line of a manifest that asks for a package.
fn is_new_dependency(path: &Path, text: &str) -> bool {
    let name = name_of(path);
    if name.ends_with("proj") || name == "Directory.Packages.props" {
        return text.contains("<PackageReference ") || text.contains("<PackageVersion ");
    }
    match name.as_str() {
        // `"name": "^1.0.0"`
        "package.json" | "composer.json" => text.split_once(':').is_some_and(|(key, value)| {
            let value = value.trim().trim_start_matches('"');
            key.trim().starts_with('"')
                && key.trim() != "\"version\""
                && (value.starts_with(['^', '~']) || value.starts_with("workspace:"))
        }),
        "Cargo.toml" => text.split_once('=').is_some_and(|(key, value)| {
            let (key, value) = (key.trim(), value.trim());
            !["version", "rust-version", "edition", "path", "name"].contains(&key)
                && (value.starts_with("\"") && value[1..].starts_with(|c: char| c.is_ascii_digit())
                    || value.starts_with('{') && value.contains("version")
                    || key.ends_with(".workspace"))
        }),
        "requirements.txt" => !text.is_empty() && !text.starts_with(['#', '-']),
        "go.mod" => text.contains(" v") && !text.starts_with("go "),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(path: &str, line: &str) -> Vec<SignalKind> {
        of_line(Path::new(path), line)
    }

    #[test]
    fn lines_say_what_to_look_at() {
        use SignalKind::*;
        assert_eq!(kinds("a.rs", "#[ignore]"), [TestSkipped]);
        assert_eq!(kinds("A.cs", "[Fact(Skip = \"later\")]"), [TestSkipped]);
        assert_eq!(kinds("a.ts", "// @ts-ignore"), [CheckSilenced]);
        assert_eq!(kinds("A.cs", "catch (Exception e) { }"), [ErrorSwallowed]);
        assert_eq!(kinds("a.rs", "todo!()"), [Unfinished]);
        assert_eq!(
            kinds("a.cs", "var password = \"hunter2hunter2\";"),
            [Secret]
        );
        assert_eq!(
            kinds("x.csproj", "<PackageReference Include=\"A\" />"),
            [NewDependency]
        );
        assert_eq!(
            kinds("package.json", "\"left-pad\": \"^1.3.0\","),
            [NewDependency]
        );
        assert_eq!(kinds("Cargo.toml", "serde = \"1\""), [NewDependency]);
    }

    #[test]
    fn ordinary_lines_say_nothing() {
        for (path, line) in [
            ("a.rs", "let token = next_token();"),
            ("a.cs", "var password = config[\"Password\"];"),
            ("a.ts", "const tokenName = 'access.token';"),
            ("package.json", "\"version\": \"1.2.0\","),
            ("Cargo.toml", "version = \"0.1.0\""),
            ("README.md", "TODO: write this"),
        ] {
            assert_eq!(kinds(path, line), [], "{line}");
        }
    }
}
