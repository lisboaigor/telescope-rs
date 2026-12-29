//! Rust imports: `mod`, `use`, `pub use` and paths written in the middle of the
//! code, such as `other::run()`.

use std::collections::BTreeSet;

use tree_sitter::Node;

use super::RawImport;
use crate::model::Language;
use crate::syntax::{nodes_with, parse, text};

/// Extracts the imports. `mod x { … }` with a body is not an import, but the
/// `use`s inside it count.
#[must_use]
pub fn extract(source: &str) -> Vec<RawImport> {
    let Some(tree) = parse(Language::Rust, source) else {
        return Vec::new();
    };
    let mut imports = Vec::new();
    // The same path is usually written many times in a file.
    let mut qualified = BTreeSet::new();
    let mut use_end = 0;
    // Asking a node for its parent searches from the root of the tree: too slow for every
    // path of a large file.
    let mut above: Vec<Node<'_>> = Vec::new();
    for node in nodes_with(&tree, source, &["use", "mod", "::"]) {
        while above
            .last()
            .is_some_and(|last| last.end_byte() <= node.start_byte())
        {
            above.pop();
        }
        match node.kind() {
            "mod_item" if node.child_by_field_name("body").is_none() => {
                imports.extend(module_import(node, source));
            }
            "use_declaration" => {
                use_end = node.end_byte();
                let Some(argument) = node.child_by_field_name("argument") else {
                    continue;
                };
                let inline = inline_modules(node, source);
                let mut paths = Vec::new();
                open_use(argument, source, Vec::new(), &mut paths);
                imports.extend(
                    paths
                        .into_iter()
                        .map(|path| RawImport::RustPath(relative_to_file(&inline, path))),
                );
            }
            "scoped_identifier" | "scoped_type_identifier" if node.start_byte() >= use_end => {
                qualified.extend(qualified_path(node, &above, source));
            }
            "token_tree" => qualified.extend(macro_paths(node, source)),
            _ => {}
        }
        if node.child_count() > 0 {
            above.push(node);
        }
    }
    imports.extend(qualified.into_iter().map(RawImport::RustQualified));
    imports
}

/// Path written in an expression or type. `None` if `node` is only part of a longer
/// path, or if it starts at a type, as in `Vec::new`. `above` has the nodes around it,
/// from the outside in.
fn qualified_path(node: Node<'_>, above: &[Node<'_>], source: &str) -> Option<Vec<String>> {
    let path = segments(node, source).filter(|path| starts_at_module(path))?;
    // In `a::B::<u8>::new`, the generic type stands between the two parts.
    let around = above
        .iter()
        .rev()
        .find(|parent| parent.kind() != "generic_type")?;
    let is_part = matches!(
        around.kind(),
        "scoped_identifier" | "scoped_type_identifier" | "visibility_modifier"
    );
    (!is_part).then(|| from_file(node, source, path))
}

/// Names of a path, without its generic arguments. `None` for `<T as Trait>::x`.
fn segments(node: Node<'_>, source: &str) -> Option<Vec<String>> {
    match node.kind() {
        "scoped_identifier" | "scoped_type_identifier" => {
            let mut path = match node.child_by_field_name("path") {
                Some(path) => segments(path, source)?,
                None => Vec::new(),
            };
            path.push(identifier(text(node.child_by_field_name("name")?, source)));
            Some(path)
        }
        "generic_type" => segments(node.child_by_field_name("type")?, source),
        "identifier" | "type_identifier" | "crate" | "self" | "super" => {
            Some(vec![identifier(text(node, source))])
        }
        _ => None,
    }
}

/// Paths among the direct tokens of a macro call, which the grammar does not group.
fn macro_paths(tree: Node<'_>, source: &str) -> Vec<Vec<String>> {
    let mut paths = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut after_separator = false;
    let mut finish = |path: Vec<String>| {
        if path.len() > 1 && starts_at_module(&path) {
            paths.push(from_file(tree, source, path));
        }
    };
    for token in tree.children(&mut tree.walk()) {
        match token.kind() {
            "::" => after_separator = true,
            "identifier" | "crate" | "self" | "super" => {
                if !after_separator {
                    finish(std::mem::take(&mut path));
                }
                path.push(identifier(text(token, source)));
                after_separator = false;
            }
            _ => {
                finish(std::mem::take(&mut path));
                after_separator = false;
            }
        }
    }
    finish(path);
    paths
}

/// Crates and modules are written in lowercase; types are not.
fn starts_at_module(path: &[String]) -> bool {
    path.first()
        .is_some_and(|name| name.starts_with(|first: char| first.is_lowercase() || first == '_'))
}

/// `path`, written at `node`, as seen from the file.
fn from_file(node: Node<'_>, source: &str, path: Vec<String>) -> Vec<String> {
    match path.first().map(String::as_str) {
        // Finding the inline modules climbs the tree: only when it matters.
        Some("self" | "super") => relative_to_file(&inline_modules(node, source), path),
        _ => path,
    }
}

/// `mod name;`. Inside `mod outer { … }` the file is `outer/name.rs`, which is
/// what the path `self::outer::name` finds.
fn module_import(node: Node<'_>, source: &str) -> Option<RawImport> {
    let name = identifier(text(node.child_by_field_name("name")?, source));
    let inline = inline_modules(node, source);
    Some(if inline.is_empty() {
        RawImport::RustModule(name)
    } else {
        RawImport::RustPath(relative_to_file(&inline, vec!["self".into(), name]))
    })
}

/// Opens a `use` tree into full paths. `prefix` is what came before `node`.
fn open_use(node: Node<'_>, source: &str, prefix: Vec<String>, paths: &mut Vec<Vec<String>>) {
    match node.kind() {
        "use_list" => {
            for child in node.named_children(&mut node.walk()) {
                open_use(child, source, prefix.clone(), paths);
            }
        }
        "scoped_use_list" => {
            let prefix = match node.child_by_field_name("path") {
                Some(path) => join(prefix, path, source),
                None => prefix,
            };
            if let Some(list) = node.child_by_field_name("list") {
                open_use(list, source, prefix, paths);
            }
        }
        "use_as_clause" => {
            if let Some(path) = node.child_by_field_name("path") {
                open_use(path, source, prefix, paths);
            }
        }
        "use_wildcard" => paths.push(match node.named_child(0) {
            Some(path) => join(prefix, path, source),
            None => prefix,
        }),
        // `a::{self}` is `a` itself.
        "self" if !prefix.is_empty() => paths.push(prefix),
        "identifier" | "scoped_identifier" | "crate" | "self" | "super" => {
            paths.push(join(prefix, node, source));
        }
        // Comments and syntax errors.
        _ => {}
    }
}

fn join(mut prefix: Vec<String>, path: Node<'_>, source: &str) -> Vec<String> {
    prefix.extend(
        text(path, source)
            .split("::")
            .map(identifier)
            .filter(|segment| !segment.is_empty()),
    );
    prefix
}

/// Name without spaces and without the `r#` of raw identifiers.
fn identifier(text: &str) -> String {
    let text = text.trim();
    text.strip_prefix("r#").unwrap_or(text).to_owned()
}

/// Names of the inline modules around `node`, from the outside in.
fn inline_modules(node: Node<'_>, source: &str) -> Vec<String> {
    let mut names: Vec<_> = std::iter::successors(node.parent(), Node::parent)
        .filter(|parent| parent.kind() == "mod_item")
        .filter_map(|module| module.child_by_field_name("name"))
        .map(|name| identifier(text(name, source)))
        .collect();
    names.reverse();
    names
}

/// Rewrites `self` and `super`, written inside the `inline` modules, as seen from
/// the file. In `mod tests`, `super::X` is `self::X`.
fn relative_to_file(inline: &[String], path: Vec<String>) -> Vec<String> {
    let ups = match path.first().map(String::as_str) {
        Some("self") => 0,
        Some("super") => path
            .iter()
            .take_while(|segment| *segment == "super")
            .count(),
        _ => return path,
    };
    let Some(depth) = inline.len().checked_sub(ups) else {
        return path[inline.len()..].to_vec();
    };
    let rest = &path[ups.max(1)..];
    std::iter::once("self")
        .chain(inline[..depth].iter().map(String::as_str))
        .chain(rest.iter().map(String::as_str))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Imports written as text: `mod a` or `a::b`.
    fn imports(source: &str) -> Vec<String> {
        extract(source)
            .into_iter()
            .map(|import| match import {
                RawImport::RustModule(name) => format!("mod {name}"),
                RawImport::RustPath(path) => path.join("::"),
                RawImport::RustQualified(path) => format!("in code {}", path.join("::")),
                RawImport::Specifier(text) => text,
            })
            .collect()
    }

    #[test]
    fn use_trees_are_opened() {
        assert_eq!(
            imports("pub use a::{self, b::{C, d as e}, f::*, /* note */ r#type::G};"),
            ["a", "a::b::C", "a::b::d", "a::f", "a::type::G"]
        );
        assert_eq!(
            imports("use {x::Y, ::z}; use super::*; use w;"),
            ["x::Y", "z", "super", "w"]
        );
    }

    #[test]
    fn only_modules_without_a_body_are_imports() {
        assert_eq!(
            imports("pub mod a; mod b { use c::D; mod e; }"),
            ["mod a", "c::D", "self::b::e"]
        );
    }

    #[test]
    fn inline_modules_do_not_change_what_self_and_super_mean() {
        assert_eq!(
            imports(
                "mod tests { use super::*; use super::a::B; use super::super::C;
                 use self::d; mod deep { use super::super::E; use super::F; } }"
            ),
            [
                "self",
                "self::a::B",
                "super::C",
                "self::tests::d",
                "self::E",
                "self::tests::F"
            ]
        );
    }

    #[test]
    fn paths_in_the_middle_of_the_code_count_once() {
        assert_eq!(
            imports(
                "use a::b;
                 fn f(x: c::d::E<g::H>) -> Vec<u8> {
                     k::run(); k::run(); Vec::new(); c::I::<u8>::new();
                     vec![m::n(), Some(o::P), q];
                 }
                 mod tests { fn t() { super::f(); assert!(super::r::s()); } }"
            ),
            [
                "a::b",
                "in code c::I::new",
                "in code c::d::E",
                "in code g::H",
                "in code k::run",
                "in code m::n",
                "in code o::P",
                "in code self::f",
                "in code self::r::s",
            ]
        );
    }

    #[test]
    fn broken_code_returns_what_it_can() {
        assert_eq!(imports("use a::B;\nfn x( {{{\n"), ["a::B"]);
        assert_eq!(imports(""), [""; 0]);
    }
}
