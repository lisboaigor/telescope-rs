//! Names a file offers to the others, by static analysis.

use tree_sitter::Node;

use crate::model::Language;
use crate::syntax::{parse, text};

/// Public names at the top of the file, in reading order.
#[must_use]
pub fn extract(language: Language, source: &str) -> Vec<String> {
    let Some(tree) = parse(language, source) else {
        return Vec::new();
    };
    let root = tree.root_node();
    let mut names = Vec::new();
    for item in root.named_children(&mut root.walk()) {
        match language {
            Language::Rust => rust_item(item, source, &mut names),
            _ => exported(item, source, &mut names),
        }
    }
    // `__private` and the like are public only for macros.
    names.retain(|name| !name.starts_with("__"));
    names
}

fn rust_item(item: Node<'_>, source: &str, names: &mut Vec<String>) {
    let is_public = item
        .named_children(&mut item.walk())
        .any(|child| child.kind() == "visibility_modifier" && text(child, source) == "pub");
    if !is_public {
        return;
    }
    if let Some(name) = item.child_by_field_name("name") {
        names.push(text(name, source).to_owned());
    } else if let Some(argument) = item.child_by_field_name("argument") {
        reexported(argument, source, names);
    }
}

/// Last name of each path of a `pub use`.
fn reexported(node: Node<'_>, source: &str, names: &mut Vec<String>) {
    match node.kind() {
        "use_list" => {
            for child in node.named_children(&mut node.walk()) {
                reexported(child, source, names);
            }
        }
        "scoped_use_list" => {
            if let Some(list) = node.child_by_field_name("list") {
                reexported(list, source, names);
            }
        }
        "use_as_clause" => {
            names.extend(field(node, "alias", source));
        }
        "scoped_identifier" => names.extend(field(node, "name", source)),
        "identifier" => names.push(text(node, source).to_owned()),
        _ => {}
    }
}

fn exported(item: Node<'_>, source: &str, names: &mut Vec<String>) {
    if item.kind() != "export_statement" {
        return;
    }
    if let Some(declaration) = item.child_by_field_name("declaration") {
        match field(declaration, "name", source) {
            Some(name) => names.push(name),
            // `export const a = 1, b = 2`.
            None => names.extend(
                declaration
                    .named_children(&mut declaration.walk())
                    .filter_map(|variable| field(variable, "name", source)),
            ),
        }
    }
    for clause in item.named_children(&mut item.walk()) {
        if clause.kind() == "export_clause" {
            names.extend(
                clause
                    .named_children(&mut clause.walk())
                    .filter_map(|name| {
                        field(name, "alias", source).or_else(|| field(name, "name", source))
                    }),
            );
        }
    }
}

fn field(node: Node<'_>, name: &str, source: &str) -> Option<String> {
    let child = node.child_by_field_name(name)?;
    Some(text(child, source).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_names_are_offered() {
        let source = "pub mod a; mod b; pub(crate) fn c() {} pub fn d() {} pub struct E;
            pub use f::{G, h::I as J}; pub mod __private; use k::L; impl E { pub fn m() {} }";
        assert_eq!(extract(Language::Rust, source), ["a", "d", "E", "G", "J"]);

        let source = "export const a = 1, b = 2; export function c() {} const d = 3;
            export class E {} export { f, g as h } from './x'; export * from './y';";
        let expected = ["a", "b", "c", "E", "f", "h"];
        assert_eq!(extract(Language::TypeScript, source), expected);
    }
}
