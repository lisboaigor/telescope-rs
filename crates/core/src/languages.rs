//! The descriptions of languages that the user added, in a folder of their own. They never come
//! from the explored project: a description may name a program to run.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::model::{Description, Language, Languages, ReviewRules};

/// Why a description cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum LanguageError {
    /// It cannot be read or written.
    #[error("{path}: {source}")]
    Io {
        /// File or folder.
        path: PathBuf,
        /// Cause.
        source: io::Error,
    },
    /// It breaks the format.
    #[error("{path} is not a description of a language: {source}")]
    Invalid {
        /// File.
        path: PathBuf,
        /// Cause.
        source: Box<toml::de::Error>,
    },
    /// There is nothing with this name.
    #[error("no language was added as {0}")]
    NotFound(String),
}

/// What most languages have in common.
pub(crate) fn basic() -> &'static Description {
    static BASIC: LazyLock<Description> = LazyLock::new(|| {
        toml::from_str(include_str!("languages/basic.toml"))
            .inspect_err(|error| tracing::error!(%error, "invalid basic description"))
            .unwrap_or_default()
    });
    &BASIC
}

/// What the review looks for in a language, if anyone described it.
pub(crate) fn review_rules(languages: &Languages, language: Language) -> Option<&ReviewRules> {
    static BUILT_IN: LazyLock<BTreeMap<String, ReviewRules>> = LazyLock::new(|| {
        toml::from_str(include_str!("languages/review.toml"))
            .inspect_err(|error| tracing::error!(%error, "invalid rules for the review"))
            .unwrap_or_default()
    });
    match language {
        Language::Rust => BUILT_IN.get("rust"),
        Language::TypeScript | Language::Tsx => BUILT_IN.get("typescript"),
        Language::JavaScript => BUILT_IN.get("javascript"),
        Language::Added(_) => languages.description(language)?.review.as_ref(),
        Language::Unknown => None,
    }
}

/// The description of a language without a grammar here.
pub(crate) fn of(languages: &Languages, language: Language) -> Option<&Description> {
    match language {
        Language::Unknown => Some(basic()),
        _ => languages.description(language),
    }
}

/// Reads every description in `folder`, in the order of their names. Without the folder there are
/// none, and those that cannot be used are left out and returned apart.
#[must_use]
pub fn load(folder: &Path) -> (Languages, Vec<LanguageError>) {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return (Languages::default(), Vec::new());
        }
        Err(source) => {
            let path = folder.to_path_buf();
            return (
                Languages::default(),
                vec![LanguageError::Io { path, source }],
            );
        }
    };
    let paths = entries.filter_map(|entry| Some(entry.ok()?.path()));
    let mut paths: Vec<_> = paths
        .filter(|path| path.extension() == Some(OsStr::new("toml")))
        .collect();
    paths.sort();
    let mut languages = Languages::default();
    let mut errors = Vec::new();
    for path in paths {
        match read(&path) {
            Ok(description) => languages.added.push(description),
            Err(error) => errors.push(error),
        }
    }
    (languages, errors)
}

/// Reads one description.
///
/// # Errors
///
/// See [`LanguageError`].
pub fn read(path: &Path) -> Result<Description, LanguageError> {
    let text = std::fs::read_to_string(path).map_err(|source| LanguageError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    toml::from_str(&text).map_err(|source| LanguageError::Invalid {
        path: path.to_path_buf(),
        source: Box::new(source),
    })
}

/// Copies a description to `folder`, in the place of the one with the same file name.
///
/// # Errors
///
/// If it is not valid, or cannot be copied.
pub fn add(folder: &Path, path: &Path) -> Result<Description, LanguageError> {
    let description = read(path)?;
    let failed = |source| LanguageError::Io {
        path: folder.to_path_buf(),
        source,
    };
    std::fs::create_dir_all(folder).map_err(failed)?;
    let stem = path.file_stem().unwrap_or(OsStr::new("language"));
    let target = folder.join(stem).with_extension("toml");
    std::fs::copy(path, target).map_err(failed)?;
    Ok(description)
}

/// Takes away the description in the file `name`, with or without `.toml`.
///
/// # Errors
///
/// If there is none, or it cannot be removed.
pub fn remove(folder: &Path, name: &str) -> Result<(), LanguageError> {
    let name = name.strip_suffix(".toml").unwrap_or(name);
    // Only what is directly in the folder.
    let is_name = Path::new(name).file_name() == Some(OsStr::new(name));
    let path = folder.join(format!("{name}.toml"));
    if !is_name || !path.is_file() {
        return Err(LanguageError::NotFound(name.to_owned()));
    }
    std::fs::remove_file(&path).map_err(|source| LanguageError::Io { path, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_basic_description_is_valid() {
        assert_eq!(basic().name, "basic");
    }

    #[test]
    fn the_rules_of_the_built_in_languages_are_valid() {
        let languages = Languages::default();
        for language in [Language::Rust, Language::Tsx, Language::JavaScript] {
            let rules = review_rules(&languages, language).unwrap();
            assert!(rules.test.is_some() && rules.check.is_some());
        }
    }
}
