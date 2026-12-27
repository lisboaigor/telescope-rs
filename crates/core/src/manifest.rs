//! Reads the project's manifests: `Cargo.toml`, `package.json` and
//! `tsconfig.json`, with only the fields the core uses, and those of the described languages.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Display;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::languages;
use crate::model::{Languages, Manifest};

/// `Cargo.toml`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct CargoManifest {
    pub package: Option<CargoPackage>,
    pub lib: Option<CargoLib>,
    #[serde(default)]
    pub bin: Vec<CargoBin>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, IgnoredAny>,
    #[serde(default)]
    pub dev_dependencies: BTreeMap<String, IgnoredAny>,
    #[serde(default)]
    pub build_dependencies: BTreeMap<String, IgnoredAny>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CargoPackage {
    pub name: String,
    /// Text, or `{ workspace = true }`.
    pub description: Option<toml::Value>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CargoLib {
    pub name: Option<String>,
}

/// `[[bin]]`.
#[derive(Debug, Deserialize)]
pub(crate) struct CargoBin {
    pub path: Option<String>,
}

/// `package.json`.
#[derive(Debug, Deserialize)]
pub(crate) struct NpmManifest {
    /// A path, or paths by the name of the program.
    pub bin: Option<serde_json::Value>,
    pub name: Option<String>,
    pub description: Option<String>,
}

/// `tsconfig.json`.
#[derive(Debug, Deserialize)]
pub(crate) struct TsConfig {
    #[serde(default, rename = "compilerOptions")]
    pub compiler_options: CompilerOptions,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct CompilerOptions {
    pub base_url: Option<String>,
    pub paths: BTreeMap<String, Vec<String>>,
}

/// The `Cargo.toml` in `folder`, if there is a valid one.
pub(crate) fn cargo(folder: &Path) -> Option<CargoManifest> {
    read(&folder.join("Cargo.toml"), |text| toml::from_str(text))
}

/// The `package.json` in `folder`, if there is a valid one.
pub(crate) fn npm(folder: &Path) -> Option<NpmManifest> {
    read(&folder.join("package.json"), |text| {
        serde_json::from_str(text)
    })
}

/// The `tsconfig.json` in `folder`, if there is a valid one.
pub(crate) fn tsconfig(folder: &Path) -> Option<TsConfig> {
    read(&folder.join("tsconfig.json"), |text| {
        serde_json::from_str(&strip_json_extras(text))
    })
}

/// The manifest of a described language that is in `folder`, and its path. Those that the user
/// described come before the best known ones.
pub(crate) fn described<'a>(
    languages: &'a Languages,
    folder: &Path,
) -> Option<(&'a Manifest, PathBuf)> {
    let entries = std::fs::read_dir(folder).ok()?;
    let names = entries.filter_map(|entry| Some(entry.ok()?.file_name()));
    let mut names: Vec<_> = names.collect();
    names.sort();
    let descriptions = languages.added.iter().chain([languages::basic()]);
    let mut manifests = descriptions.flat_map(|description| &description.manifests);
    manifests.find_map(|manifest| {
        let found = names
            .iter()
            .find(|name| match manifest.file.strip_prefix("*.") {
                Some(extension) => Path::new(name).extension() == Some(OsStr::new(extension)),
                None => **name == *manifest.file,
            })?;
        Some((manifest, folder.join(found)))
    })
}

/// Reads a manifest. Missing is normal; unreadable or invalid becomes a warning.
fn read<T, E: Display>(path: &Path, parse: impl FnOnce(&str) -> Result<T, E>) -> Option<T> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return None,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "unreadable manifest");
            return None;
        }
    };
    parse(text.trim_start_matches('\u{feff}'))
        .inspect_err(|error| tracing::warn!(path = %path.display(), %error, "invalid manifest"))
        .ok()
}

/// Removes the comments and trailing commas that `tsconfig.json` accepts and
/// JSON does not. Strings stay untouched.
fn strip_json_extras(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(char) = chars.next() {
        match (char, chars.peek()) {
            ('"', _) => {
                output.push('"');
                while let Some(char) = chars.next() {
                    output.push(char);
                    match char {
                        '\\' => output.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            ('/', Some('/')) => while chars.next_if(|&char| char != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for char in chars.by_ref() {
                    if (previous, char) == ('*', '/') {
                        break;
                    }
                    previous = char;
                }
            }
            ('}' | ']', _) => {
                // A string ends in a quote, so this comma is always a separator.
                let kept = output.trim_end();
                output.truncate(kept.strip_suffix(',').unwrap_or(kept).len());
                output.push(char);
            }
            _ => output.push(char),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_extras_are_removed_outside_strings() {
        let text = r#"{
            // line, with "quotes"
            "a": ["src/*", "x//y",], /* block, } */
            "b": "\"/* kept */,}",
        }"#;
        let value: serde_json::Value = serde_json::from_str(&strip_json_extras(text)).unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "a": ["src/*", "x//y"], "b": "\"/* kept */,}" })
        );
    }
}
