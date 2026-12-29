//! Which modules may not import which: rules the project writes in
//! [`FILE`](self::FILE), at its root.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::model::{FileId, ModuleId, Project};
use crate::query::module_of;

/// Name of the file with the rules.
pub const FILE: &str = "tscope.toml";

/// The name the file had before the program was renamed. It is read if there is no [`FILE`].
const OLD_FILE: &str = "telescope-rs.toml";

/// Where the rules of the project in `root` are, if it has them.
#[must_use]
pub fn file(root: &Path) -> Option<PathBuf> {
    let mut paths = [FILE, OLD_FILE].into_iter().map(|name| root.join(name));
    paths.find(|path| path.exists())
}

/// Content of [`FILE`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// Names of the layers of the map, from the top.
    #[serde(default)]
    pub layers: Vec<String>,
    /// Report of the coverage of the tests, when it is not where it is usually found.
    #[serde(default)]
    pub coverage: Option<PathBuf>,
    /// Words of the paths that ask for more care in a review, besides the usual ones.
    #[serde(default)]
    pub sensitive: Vec<String>,
    /// What is forbidden.
    #[serde(default)]
    pub forbid: Vec<Rule>,
}

/// `from` may not import any of `to`. `*` stands for every module.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Name of the module that imports.
    pub from: String,
    /// Names of the modules it may not import.
    pub to: Vec<String>,
    /// Why, to be shown with each violation.
    #[serde(default)]
    pub because: Option<String>,
}

/// An import that a rule forbids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Violation {
    /// Position in [`Rules::forbid`].
    pub rule: usize,
    /// Who imports.
    pub from: FileId,
    /// What it imports.
    pub to: FileId,
}

/// Why the rules cannot be checked.
#[derive(Debug, thiserror::Error)]
pub enum RulesError {
    /// There is no file, or it cannot be read.
    #[error("could not read {path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
    /// The file is not what is expected.
    #[error("invalid {path}: {source}")]
    Invalid {
        /// The file.
        path: PathBuf,
        /// Cause.
        source: toml::de::Error,
    },
    /// A rule about nothing would always pass, and hide a typo.
    #[error("no module is called “{0}”")]
    UnknownModule(String),
}

/// Reads the rules of the project in `root`.
///
/// # Errors
///
/// See [`RulesError`].
pub fn read(root: &Path) -> Result<Rules, RulesError> {
    let path = file(root).unwrap_or_else(|| root.join(FILE));
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(source) => return Err(RulesError::Io { path, source }),
    };
    toml::from_str(&text).map_err(|source| RulesError::Invalid { path, source })
}

/// Imports the rules forbid, in rule order and then in path order.
///
/// # Errors
///
/// [`RulesError::UnknownModule`] if a rule names a module that does not exist.
pub fn check(project: &Project, rules: &Rules) -> Result<Vec<Violation>, RulesError> {
    let mut violations = Vec::new();
    for (index, rule) in rules.forbid.iter().enumerate() {
        let from = named(project, &rule.from)?;
        let mut to = Vec::new();
        for name in &rule.to {
            to.extend(named(project, name)?);
        }
        for (file, imports) in project.files.iter().zip(&project.imports.imports) {
            let own = module_of(project, file.id);
            if !from.contains(&own) {
                continue;
            }
            let forbidden = imports.iter().filter(|&&import| {
                let other = module_of(project, import);
                // With `*`, a module may still import itself.
                other != own && to.contains(&other)
            });
            violations.extend(forbidden.map(|&import| Violation {
                rule: index,
                from: file.id,
                to: import,
            }));
        }
    }
    Ok(violations)
}

fn named(project: &Project, name: &str) -> Result<Vec<ModuleId>, RulesError> {
    let modules: Vec<_> = project
        .modules
        .iter()
        .filter(|module| name == "*" || module.name == name)
        .map(|module| module.id)
        .collect();
    if modules.is_empty() {
        return Err(RulesError::UnknownModule(name.to_owned()));
    }
    Ok(modules)
}
