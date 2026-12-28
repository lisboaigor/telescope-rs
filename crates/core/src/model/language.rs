//! Languages: the ones the program is born with, and the ones the user adds with a description.

use std::ffi::OsStr;
use std::path::Path;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::SymbolKind;

/// Language of a source file. Defines which grammar and which import rules apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    /// Rust.
    Rust,
    /// TypeScript without JSX.
    TypeScript,
    /// TypeScript with JSX.
    Tsx,
    /// JavaScript, with or without JSX.
    JavaScript,
    /// One that the user added: a position in [`Languages::added`].
    Added(u16),
    /// One that nobody described. It is read by what most languages have in common.
    Unknown,
}

/// The languages that the user added.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Languages {
    /// Descriptions. If two of them want the same file, the first one gets it.
    pub added: Vec<Description>,
}

/// How to read a language, in a file that the user adds. It is only data: nothing in it runs,
/// besides the program of [`Server`]. The format is in `docs/languages.md`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    /// Its name, for people.
    pub name: String,
    /// Extensions of its files, or whole names, such as `Rakefile`.
    pub files: Vec<String>,
    /// Files that stand for a folder, from the most to the least important.
    #[serde(default)]
    pub main: Vec<String>,
    /// How the text is made.
    #[serde(default)]
    pub text: Text,
    /// What a file declares. The first pattern that finds a name decides what it is.
    #[serde(default)]
    pub declares: Vec<Declares>,
    /// What a file imports.
    #[serde(default)]
    pub imports: Vec<Imports>,
    /// Name of the library, in the group `name`, of an import that leads out of the project. What
    /// does not match, such as the standard library, is not one.
    #[serde(default)]
    pub library: Option<Pattern>,
    /// How files that share a package see each other. Without it, only imports link files.
    #[serde(default)]
    pub package: Option<Package>,
    /// Files that make their folder a module.
    #[serde(default)]
    pub manifests: Vec<Manifest>,
    /// Who answers about its symbols.
    #[serde(default)]
    pub server: Option<Server>,
    /// What the review of a change looks for. Without it, only what any line tells.
    #[serde(default)]
    pub review: Option<ReviewRules>,
    /// Words it uses for some kinds: `protocol` for an interface.
    #[serde(default)]
    pub words: std::collections::BTreeMap<SymbolKind, String>,
}

/// What the review of a change looks for. Comments are blank for every pattern, and so is
/// what is between the `"` of a string.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReviewRules {
    /// Finds a test up to the `(` of its parameters, with what it is called in the group `name`.
    pub test: Option<Pattern>,
    /// Finds each check of a test.
    pub check: Option<Pattern>,
    /// Finds the checks that say little, such as that something is not null.
    pub weak_check: Option<Pattern>,
    /// Finds an error that is dropped. One with a comment is a decision, and is not told.
    pub dropped_error: Option<Pattern>,
    /// Searched in what `dropped_error` found: errors that are fine to drop.
    pub harmless_error: Option<Pattern>,
    /// Finds code that only says that it is not written yet.
    pub unwritten: Option<Pattern>,
    /// A call may leave parameters out, or pass more, and still be right.
    pub loose_calls: bool,
}

/// How the text of a language is made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Text {
    /// What starts a comment that goes to the end of the line.
    pub line_comments: Vec<String>,
    /// Start and end of the other comments.
    pub block_comments: Vec<(String, String)>,
    /// Marks around strings. Those with three letters, and `` ` ``, go through several lines.
    pub strings: Vec<String>,
    /// Words of the language.
    pub keywords: Vec<String>,
    /// How a declaration ends.
    pub blocks: Blocks,
}

/// How to find where a declaration ends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Blocks {
    /// `{` and `}`.
    #[default]
    Braces,
    /// By the indentation, with or without an `end`.
    Indent,
}

/// A form of declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declares {
    /// What it declares.
    pub kind: SymbolKind,
    /// Finds it, with the name in the group `name`. Strings and comments are blank for it.
    pub pattern: Pattern,
    /// Tells what the others can use, in the text that `pattern` found. Without it, everything.
    #[serde(default)]
    pub public: Option<Pattern>,
}

/// A form of import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Imports {
    /// Finds it, with what is imported in the group `path` and, if they come apart, the names
    /// taken from there in the group `names`. Comments are blank for it.
    pub pattern: Pattern,
    /// Only look inside of what this one finds, in the group `body`.
    #[serde(default)]
    pub inside: Option<Pattern>,
    /// What `path` is.
    pub to: ImportTarget,
    /// What separates the parts of `path`.
    #[serde(default = "dot")]
    pub separator: String,
}

fn dot() -> String {
    ".".into()
}

/// What an import leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportTarget {
    /// A file, by its path: from the folder of who imports or, if it is not there, the end of
    /// the path of some file.
    File,
    /// A file or folder, by names. Separators at the start go up from the folder of the file.
    Module,
    /// A package, or a name in it. Leads to the files that declare what is used of it.
    Package,
    /// Anything that looks like a file of the project. If nothing does, it is not an import.
    Guess,
}

/// How files that share a package see each other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Package {
    /// Finds its name, in the group `name`, in the text of the file.
    pub pattern: Option<Pattern>,
    /// Finds its name, in the group `name`, in the path of the file.
    pub path: Option<Pattern>,
    /// A manifest whose name comes before the path of the folder, in what is imported.
    pub prefix: Option<String>,
    /// Languages with the same family share their packages.
    pub family: Option<String>,
    /// Whether what is in the packages around it needs no import either.
    pub sees_parents: bool,
    /// Whether functions and constants count too, and not only types.
    pub shares_all: bool,
}

/// A file that makes its folder a module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Its name, or `*.` and its extension.
    pub file: String,
    /// Finds the name of the module, in the group `name`. Without it, the name of the folder.
    #[serde(default)]
    pub name: Option<Pattern>,
    /// Finds what the module says about itself, in the group `text`.
    #[serde(default)]
    pub summary: Option<Pattern>,
}

/// Program that speaks LSP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    /// The program and its arguments. It must not write to the project it reads.
    pub command: Vec<String>,
    /// What the protocol calls the language.
    pub language_id: String,
}

/// A regular expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Pattern(Regex);

impl Pattern {
    /// What to search with.
    #[must_use]
    pub const fn regex(&self) -> &Regex {
        &self.0
    }

    /// The first text it finds in the group `group`.
    #[must_use]
    pub fn find<'a>(&self, text: &'a str, group: &str) -> Option<&'a str> {
        Some(self.0.captures(text)?.name(group)?.as_str())
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl Eq for Pattern {}

impl TryFrom<String> for Pattern {
    type Error = regex::Error;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        // `^` and `$` are about lines: the text is always a whole file.
        let regex = regex::RegexBuilder::new(&text).multi_line(true).build()?;
        Ok(Self(regex))
    }
}

impl From<Pattern> for String {
    fn from(pattern: Pattern) -> Self {
        pattern.0.as_str().to_owned()
    }
}

/// Extensions of what is not code: text, data, media and what programs generate.
const NOT_CODE: &[&str] = &[
    "7z",
    "adoc",
    "ai",
    "avi",
    "avif",
    "bak",
    "bin",
    "bmp",
    "cer",
    "cfg",
    "class",
    "conf",
    "crt",
    "csproj",
    "csv",
    "dat",
    "db",
    "diff",
    "dll",
    "doc",
    "docx",
    "ds_store",
    "dylib",
    "editorconfig",
    "env",
    "eot",
    "eps",
    "exe",
    "fsproj",
    "gif",
    "gitignore",
    "golden",
    "gradle",
    "gz",
    "icns",
    "ico",
    "iml",
    "in",
    "ini",
    "ipynb",
    "jar",
    "jpeg",
    "jpg",
    "json",
    "json5",
    "jsonc",
    "jsonl",
    "key",
    "lock",
    "log",
    "map",
    "markdown",
    "md",
    "mdx",
    "mod",
    "mov",
    "mp3",
    "mp4",
    "o",
    "odt",
    "ogg",
    "orig",
    "otf",
    "out",
    "patch",
    "pbxproj",
    "pdf",
    "pem",
    "plist",
    "png",
    "po",
    "pot",
    "ppt",
    "pptx",
    "properties",
    "props",
    "psd",
    "pyc",
    "rej",
    "resx",
    "rst",
    "rtf",
    "sample",
    "sln",
    "slnx",
    "snap",
    "so",
    "sqlite",
    "storyboard",
    "sum",
    "svg",
    "tar",
    "targets",
    "template",
    "tgz",
    "tif",
    "tiff",
    "tmp",
    "toml",
    "tsbuildinfo",
    "tsv",
    "ttf",
    "txt",
    "wasm",
    "wav",
    "webm",
    "webmanifest",
    "webp",
    "woff",
    "woff2",
    "work",
    "xcconfig",
    "xcf",
    "xib",
    "xls",
    "xlsx",
    "xml",
    "yaml",
    "yml",
    "zip",
];

impl Languages {
    /// Language of a path, by extension or name. An extension that nobody described is some
    /// language too, unless it is known not to be code. `.d.ts` files do not count: they are
    /// declarations, not structure.
    #[must_use]
    pub fn of(&self, path: &Path) -> Option<Language> {
        let extension = path.extension().and_then(OsStr::to_str);
        let inner = path.file_stem().map(Path::new).and_then(Path::extension);
        let has_inner = |text: &str| inner == Some(OsStr::new(text));
        match extension {
            Some("rs") => return Some(Language::Rust),
            Some("ts" | "mts" | "cts") => {
                return (!has_inner("d")).then_some(Language::TypeScript);
            }
            Some("tsx") => return Some(Language::Tsx),
            // Nobody writes what is minified.
            Some("js" | "jsx" | "mjs" | "cjs") => {
                return (!has_inner("min")).then_some(Language::JavaScript);
            }
            _ => {}
        }
        let name = path.file_name()?.to_str()?;
        let is_of = |description: &Description| {
            let mut files = description.files.iter();
            files.any(|file| Some(file.as_str()) == extension || file == name)
        };
        if let Some(index) = self.added.iter().position(is_of) {
            return u16::try_from(index).ok().map(Language::Added);
        }
        let extension = extension?;
        let is_word = extension.len() <= 12
            && extension.starts_with(|first: char| first.is_ascii_alphabetic())
            && extension.chars().all(|char| char.is_ascii_alphanumeric());
        let is_code = is_word
            && !has_inner("min")
            && NOT_CODE
                .binary_search(&extension.to_ascii_lowercase().as_str())
                .is_err();
        is_code.then_some(Language::Unknown)
    }

    /// The description of a language that the user added.
    #[must_use]
    pub fn description(&self, language: Language) -> Option<&Description> {
        match language {
            Language::Added(index) => self.added.get(usize::from(index)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_code_can_be_searched() {
        assert!(NOT_CODE.is_sorted());
    }

    #[test]
    fn language_comes_from_the_name() {
        let ruby = Description {
            files: vec!["rb".into(), "Rakefile".into()],
            ..Description::default()
        };
        let languages = Languages { added: vec![ruby] };
        for (path, expected) in [
            ("src/lib.rs", Some(Language::Rust)),
            ("a.ts", Some(Language::TypeScript)),
            ("a.test.mts", Some(Language::TypeScript)),
            ("a.cts", Some(Language::TypeScript)),
            ("d.ts", Some(Language::TypeScript)),
            ("a.tsx", Some(Language::Tsx)),
            ("a.d.ts", None),
            ("a.d.mts", None),
            ("a.js", Some(Language::JavaScript)),
            ("a.min.js", None),
            ("a.rb", Some(Language::Added(0))),
            ("b/Rakefile", Some(Language::Added(0))),
            ("a.zig", Some(Language::Unknown)),
            ("a.json", None),
            ("a.JPG", None),
            ("Makefile", None),
            (".rs", None),
        ] {
            assert_eq!(languages.of(Path::new(path)), expected, "{path}");
        }
    }
}
