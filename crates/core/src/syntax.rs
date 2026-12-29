//! Reads the syntax of a file: with a grammar for the languages the program is born with, and by the
//! patterns of its description for the others.

use serde::{Deserialize, Serialize};
use tree_sitter::{Node, Parser, Tree};

use crate::model::Language;

pub(crate) mod outline;
pub(crate) mod plain;

/// A piece of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    /// Position in [`Source::lines`](crate::source::Source::lines).
    pub line: usize,
    /// First byte in the line.
    pub start: usize,
    /// Byte after the last one.
    pub end: usize,
    /// What it is.
    pub kind: TokenKind,
}

/// What a piece of code is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TokenKind {
    /// Word of the language.
    Keyword,
    /// Comment.
    Comment,
    /// Text.
    String,
    /// Number, `true`, `false` and the like.
    Literal,
    /// Name of a type.
    Type,
    /// Name of a function, where it is declared or called.
    Function,
}

/// Grammar of a language. `None` if there is none: see [`plain`].
fn grammar(language: Language) -> Option<tree_sitter::Language> {
    Some(match language {
        Language::Rust => tree_sitter_rust::LANGUAGE.into(),
        Language::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        // It reads all of JavaScript too.
        Language::Tsx | Language::JavaScript => tree_sitter_typescript::LANGUAGE_TSX.into(),
        Language::Added(_) | Language::Unknown => return None,
    })
}

/// Syntax tree of `source`. `None` without a grammar.
pub(crate) fn parse(language: Language, source: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&grammar(language)?)
        .inspect_err(|error| tracing::error!(%error, "incompatible grammar"))
        .ok()?;
    parser.parse(source, None)
}

/// Every node of the tree, each parent before its children. Does not recurse:
/// generated code may be nested deeper than the stack allows.
pub(crate) fn nodes(tree: &Tree) -> impl Iterator<Item = Node<'_>> {
    walk(tree, |_| true)
}

/// The same as [`nodes`], without what is inside of nodes that have none of `marks` in
/// their text. Most of a large file is data, and walking through it takes long.
pub(crate) fn nodes_with<'t>(
    tree: &'t Tree,
    source: &str,
    marks: &[&str],
) -> impl Iterator<Item = Node<'t>> {
    let mut places: Vec<usize> = marks
        .iter()
        .flat_map(|mark| source.match_indices(mark))
        .map(|(place, _)| place)
        .collect();
    places.sort_unstable();
    walk(tree, move |node| {
        let next = places.partition_point(|&place| place < node.start_byte());
        places
            .get(next)
            .is_some_and(|&place| place < node.end_byte())
    })
}

fn walk<'t>(tree: &'t Tree, enters: impl Fn(Node<'t>) -> bool) -> impl Iterator<Item = Node<'t>> {
    let mut cursor = tree.walk();
    let mut next = Some(cursor.node());
    std::iter::from_fn(move || {
        let node = next?;
        let mut moved = (enters(node) && cursor.goto_first_child()) || cursor.goto_next_sibling();
        while !moved && cursor.goto_parent() {
            moved = cursor.goto_next_sibling();
        }
        next = moved.then(|| cursor.node());
        Some(node)
    })
}

/// Text of a node.
pub(crate) fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    source.get(node.byte_range()).unwrap_or_default()
}
