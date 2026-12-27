//! The versions of tree-sitter and of the grammars are compatible.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use tree_sitter::{Language, Parser};

fn parses(language: Language, source: &str) -> bool {
    let mut parser = Parser::new();
    parser.set_language(&language).unwrap();
    !parser.parse(source, None).unwrap().root_node().has_error()
}

#[test]
fn grammars_load_and_parse() {
    assert!(parses(
        tree_sitter_rust::LANGUAGE.into(),
        "mod a; use crate::a::{b, c};"
    ));
    assert!(parses(
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        "import type { A } from './a';"
    ));
    assert!(parses(
        tree_sitter_typescript::LANGUAGE_TSX.into(),
        "export const B = () => <b>hi</b>;"
    ));
}
