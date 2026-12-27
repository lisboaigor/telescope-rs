//! The text of a file, ready to be shown: lines and what each piece is. Which color a
//! piece has is up to the UI.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tree_sitter::Node;

use crate::languages;
use crate::model::{Description, Language, Languages, Location};
use crate::syntax::{nodes, outline, parse, plain};

pub use crate::syntax::outline::Declaration;
pub use crate::syntax::{Token, TokenKind};

/// Larger files are generated or are data: only their beginning is read.
const MAX_BYTES: usize = 1 << 20;

/// Text of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Lines, without the line break.
    pub lines: Vec<String>,
    /// Pieces that are not ordinary text, in reading order. They do not overlap and none
    /// crosses a line.
    pub tokens: Vec<Token>,
    /// What the file declares, in reading order.
    pub outline: Vec<Declaration>,
    /// The file is too large, and the end is missing.
    pub is_cut: bool,
}

/// Reads a file. The language comes from its name; without one, there are no tokens.
///
/// # Errors
///
/// If the file cannot be read.
pub fn read(languages: &Languages, path: &Path) -> std::io::Result<Source> {
    let mut bytes = std::fs::read(path)?;
    let is_cut = bytes.len() > MAX_BYTES;
    bytes.truncate(MAX_BYTES);
    let text = String::from_utf8_lossy(&bytes);
    let source = analyze(languages, languages.of(path), &text);
    Ok(Source { is_cut, ..source })
}

/// Where `name` is declared in these files, in their order. The ones that cannot be read are
/// skipped.
#[must_use]
pub fn declarations(languages: &Languages, paths: &[PathBuf], name: &str) -> Vec<Location> {
    let found = paths.iter().filter_map(|path| {
        let source = read(languages, path).ok()?;
        let places = source.outline.iter().filter(|other| other.name == name);
        let places = places.map(|declaration| {
            let line = declaration.line;
            let text = source.lines.get(line.saturating_sub(1) as usize);
            let start = text.and_then(|text| text.find(name)).unwrap_or(0);
            Location {
                path: path.clone(),
                line,
                column: u32::try_from(start + 1).unwrap_or(1),
            }
        });
        Some(places.collect::<Vec<_>>())
    });
    found.flatten().collect()
}

/// Splits `text` into lines and finds what each piece is.
#[must_use]
pub fn analyze(languages: &Languages, language: Option<Language>, text: &str) -> Source {
    let lines = text.lines().map(str::to_owned).collect();
    let source = Source {
        lines,
        ..Source::default()
    };
    let Some(language) = language else {
        return source;
    };
    match languages::of(languages, language) {
        Some(description) => described(source, description, text),
        None => with_grammar(source, language, text),
    }
}

fn described(source: Source, description: &Description, text: &str) -> Source {
    Source {
        tokens: plain::tokens(description, text),
        outline: plain::declarations(description, text),
        ..source
    }
}

fn with_grammar(source: Source, language: Language, text: &str) -> Source {
    let Some(tree) = parse(language, text) else {
        return source;
    };
    let mut tokens = Vec::new();
    let mut end = 0;
    for node in nodes(&tree) {
        // Inside of a string or comment that has already been taken whole.
        if node.start_byte() < end {
            continue;
        }
        if let Some(kind) = kind(node) {
            end = node.end_byte();
            split_by_line(node, kind, &source.lines, &mut tokens);
        }
    }
    Source {
        tokens,
        outline: outline::extract(language, &tree, text),
        ..source
    }
}

fn split_by_line(node: Node<'_>, kind: TokenKind, lines: &[String], tokens: &mut Vec<Token>) {
    let (from, to) = (node.start_position(), node.end_position());
    for line in from.row..=to.row {
        let length = lines.get(line).map_or(0, String::len);
        let start = if line == from.row { from.column } else { 0 };
        let end = if line == to.row { to.column } else { length };
        if start < end.min(length) {
            tokens.push(Token {
                line,
                start,
                end: end.min(length),
                kind,
            });
        }
    }
}

fn kind(node: Node<'_>) -> Option<TokenKind> {
    let name = node.kind();
    if name.contains("comment") {
        return Some(TokenKind::Comment);
    }
    Some(match name {
        "string_literal" | "raw_string_literal" | "char_literal" | "string" | "template_string"
        | "regex" => TokenKind::String,
        "integer_literal" | "float_literal" | "boolean_literal" | "number" | "true" | "false"
        | "null" | "undefined" => TokenKind::Literal,
        "type_identifier" | "primitive_type" | "predefined_type" => TokenKind::Type,
        "self" | "super" | "crate" | "this" | "mutable_specifier" => TokenKind::Keyword,
        "identifier" | "property_identifier" | "field_identifier" if names_function(node) => {
            TokenKind::Function
        }
        // The words of the language are the anonymous nodes made of letters.
        _ if !node.is_named() && name.starts_with(|first: char| first.is_ascii_lowercase()) => {
            TokenKind::Keyword
        }
        _ => return None,
    })
}

/// Whether `node` is the name in a declaration or call of a function.
fn names_function(node: Node<'_>) -> bool {
    let is_field = |parent: Node<'_>, field: &str| parent.child_by_field_name(field) == Some(node);
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        "function_item"
        | "function_signature_item"
        | "function_declaration"
        | "method_definition"
        | "method_signature" => is_field(parent, "name"),
        "macro_invocation" => is_field(parent, "macro"),
        "call_expression" => is_field(parent, "function"),
        // `a.run()` and `a::run()`.
        "field_expression" | "member_expression" | "scoped_identifier" => {
            let is_last = ["field", "property", "name"]
                .iter()
                .any(|field| is_field(parent, field));
            is_last
                && parent.parent().is_some_and(|call| {
                    call.kind() == "call_expression"
                        && call.child_by_field_name("function") == Some(parent)
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_are_classified_and_split_by_line() {
        let text = "/* a\nb */\npub fn run(x: u8) -> Cart { x.add(\"ação\", 1) }";
        let source = analyze(&Languages::default(), Some(Language::Rust), text);
        let pieces: Vec<_> = source
            .tokens
            .iter()
            .map(|token| {
                (
                    &source.lines[token.line][token.start..token.end],
                    token.kind,
                )
            })
            .collect();
        assert_eq!(
            pieces,
            [
                ("/* a", TokenKind::Comment),
                ("b */", TokenKind::Comment),
                ("pub", TokenKind::Keyword),
                ("fn", TokenKind::Keyword),
                ("run", TokenKind::Function),
                ("u8", TokenKind::Type),
                ("Cart", TokenKind::Type),
                ("add", TokenKind::Function),
                ("\"ação\"", TokenKind::String),
                ("1", TokenKind::Literal),
            ]
        );
    }

    fn declared(language: Language, text: &str) -> Vec<(String, usize, u32)> {
        let outline = analyze(&Languages::default(), Some(language), text).outline;
        outline
            .into_iter()
            .map(|item| {
                (
                    format!("{:?} {}", item.kind, item.name),
                    item.depth,
                    item.line,
                )
            })
            .collect()
    }

    #[test]
    fn the_outline_has_declarations_without_detail() {
        let rust = "mod a;\npub struct S { x: u8 }\nimpl<T> fmt::Display for S<T> {\n  \
                    fn fmt() { fn hidden() {} }\n}\nfn run() {}\nmod tests { fn t() {} }\nuse b::C;";
        let expected = [
            ("Module a", 0, 1),
            ("Struct S", 0, 2),
            ("Impl impl fmt::Display for S<T>", 0, 3),
            ("Method fmt", 1, 4),
            ("Function run", 0, 6),
            ("Module tests", 0, 7),
            ("Function t", 1, 7),
        ];
        let expected = expected.map(|(name, depth, line)| (name.to_owned(), depth, line));
        assert_eq!(declared(Language::Rust, rust), expected);

        let typescript = "import x from 'y';\nexport class Cart { items = 1;\n  add() {} }\n\
                          export const total = () => 1, MAX = 2;\nexport interface I { a: 1 }\n\
                          export default function run() { const inner = 1; }\ntype T = 1;";
        let expected = [
            ("Class Cart", 0, 2),
            ("Method add", 1, 3),
            ("Function total", 0, 4),
            ("Constant MAX", 0, 4),
            ("Interface I", 0, 5),
            ("Function run", 0, 6),
            ("TypeAlias T", 0, 7),
        ];
        let expected = expected.map(|(name, depth, line)| (name.to_owned(), depth, line));
        assert_eq!(declared(Language::TypeScript, typescript), expected);
        assert_eq!(declared(Language::Tsx, typescript), expected);
    }

    #[test]
    fn the_outline_says_what_others_can_use() {
        let public = |language, text: &str| -> Vec<String> {
            let outline = analyze(&Languages::default(), Some(language), text).outline;
            let public = outline.into_iter().filter(|item| item.is_public);
            public.map(|item| item.name).collect()
        };
        let rust = "pub fn a() {} fn b() {} pub(crate) struct C; impl C { fn d() {} pub fn e() {} }
            impl T for C { fn f() {} } trait G { fn h(); }";
        assert_eq!(
            public(Language::Rust, rust),
            ["a", "C", "impl C", "e", "impl T for C", "f", "h"]
        );
        let typescript = "export const a = 1; const b = 2; export default class C { d() {}
            private e() {} } function f() {}";
        assert_eq!(public(Language::TypeScript, typescript), ["a", "C", "d"]);
        let outline = analyze(
            &Languages::default(),
            Some(Language::Rust),
            "fn a() {\n}\nfn b() {}",
        )
        .outline;
        assert_eq!((outline[0].last_line, outline[1].last_line), (2, 3));
    }

    #[test]
    fn other_files_are_plain_text() {
        let source = analyze(&Languages::default(), None, "fn a\r\nb\n");
        assert_eq!(source.lines, ["fn a", "b"]);
        assert!(source.tokens.is_empty());
    }
}
