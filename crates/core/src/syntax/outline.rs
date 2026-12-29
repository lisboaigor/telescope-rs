//! What a file declares, by static analysis: enough to see its structure at once, without
//! a language server.

use serde::{Deserialize, Serialize};
use tree_sitter::{Node, Tree};

use super::text;
use crate::model::{Language, SymbolKind};

/// Something declared in a file. Fields and variants are left out: they are detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declaration {
    /// Name. For a Rust block, `impl Type` or `impl Trait for Type`.
    pub name: String,
    /// Classification.
    pub kind: SymbolKind,
    /// How many declarations it is inside of.
    pub depth: usize,
    /// Line of the name, from 1.
    pub line: u32,
    /// Line where it ends, from 1.
    pub last_line: u32,
    /// The others can use it: `pub`, `export` or part of something public.
    pub is_public: bool,
}

/// Declarations in reading order.
pub(crate) fn extract(language: Language, tree: &Tree, source: &str) -> Vec<Declaration> {
    let mut found = Vec::new();
    inside(language, tree.root_node(), source, 0, &mut found);
    found
}

/// Declarations directly inside `parent`, each followed by its own.
fn inside(
    language: Language,
    parent: Node<'_>,
    source: &str,
    depth: usize,
    found: &mut Vec<Declaration>,
) {
    for node in parent.named_children(&mut parent.walk()) {
        // `export` and `declare` only wrap what they declare, and so does the statement
        // around a `namespace`.
        if matches!(
            node.kind(),
            "export_statement"
                | "ambient_declaration"
                | "expression_statement"
                | "lexical_declaration"
                | "variable_declaration"
        ) {
            inside(language, node, source, depth, found);
            continue;
        }
        let declared = match language {
            Language::Rust => rust(node, source),
            _ => typescript(node, source),
        };
        let Some((kind, name)) = declared else {
            continue;
        };
        let at = node.child_by_field_name("name").unwrap_or(node);
        found.push(Declaration {
            name,
            kind: match kind {
                SymbolKind::Function if is_member(parent) => SymbolKind::Method,
                kind => kind,
            },
            depth,
            line: line(at.start_position().row),
            last_line: line(node.end_position().row),
            is_public: is_public(language, node, source),
        });
        // What is inside a function is not structure.
        let holds_others = matches!(
            kind,
            SymbolKind::Module | SymbolKind::Interface | SymbolKind::Impl | SymbolKind::Class
        );
        if let Some(body) = node.child_by_field_name("body").filter(|_| holds_others) {
            inside(language, body, source, depth + 1, found);
        }
    }
}

fn line(row: usize) -> u32 {
    u32::try_from(row + 1).unwrap_or(u32::MAX)
}

fn is_public(language: Language, node: Node<'_>, source: &str) -> bool {
    let has = |kind: &str, test: &dyn Fn(&str) -> bool| {
        let mut cursor = node.walk();
        let mut children = node.named_children(&mut cursor);
        children.any(|child| child.kind() == kind && test(text(child, source)))
    };
    // Up through what only wraps it, and the body it is in.
    let owner = std::iter::successors(node.parent(), Node::parent).find(|parent| {
        !matches!(
            parent.kind(),
            "declaration_list" | "class_body" | "lexical_declaration" | "variable_declaration"
        )
    });
    let owner_is = |kinds: &[&str]| owner.is_some_and(|owner| kinds.contains(&owner.kind()));
    match language {
        Language::Rust => {
            // What a trait asks for is as public as the trait.
            let is_of_trait = owner_is(&["trait_item"])
                || owner.is_some_and(|owner| owner.child_by_field_name("trait").is_some());
            node.kind() == "impl_item"
                || is_of_trait
                || has("visibility_modifier", &|text| text.starts_with("pub"))
        }
        _ => {
            if owner_is(&["class_declaration", "abstract_class_declaration"]) {
                !has("accessibility_modifier", &|text| text != "public")
                    && !has("private_property_identifier", &|_| true)
            } else {
                owner_is(&["export_statement"])
            }
        }
    }
}

/// Whether what is directly inside `body` belongs to a type.
fn is_member(body: Node<'_>) -> bool {
    body.parent()
        .is_some_and(|owner| matches!(owner.kind(), "impl_item" | "trait_item"))
}

fn rust(node: Node<'_>, source: &str) -> Option<(SymbolKind, String)> {
    let kind = match node.kind() {
        "mod_item" => SymbolKind::Module,
        "struct_item" | "union_item" => SymbolKind::Struct,
        "enum_item" => SymbolKind::Enum,
        "trait_item" => SymbolKind::Interface,
        "type_item" | "associated_type" => SymbolKind::TypeAlias,
        "const_item" | "static_item" => SymbolKind::Constant,
        "function_item" | "function_signature_item" | "macro_definition" => SymbolKind::Function,
        "impl_item" => {
            let target = text(node.child_by_field_name("type")?, source);
            let name = match node.child_by_field_name("trait") {
                Some(of_trait) => format!("impl {} for {target}", text(of_trait, source)),
                None => format!("impl {target}"),
            };
            return Some((SymbolKind::Impl, name));
        }
        _ => return None,
    };
    let name = text(node.child_by_field_name("name")?, source).to_owned();
    Some((kind, name))
}

fn typescript(node: Node<'_>, source: &str) -> Option<(SymbolKind, String)> {
    let kind = match node.kind() {
        "class_declaration" | "abstract_class_declaration" => SymbolKind::Class,
        "interface_declaration" => SymbolKind::Interface,
        "type_alias_declaration" => SymbolKind::TypeAlias,
        "enum_declaration" => SymbolKind::Enum,
        "internal_module" | "module" => SymbolKind::Module,
        "function_declaration" | "generator_function_declaration" | "function_signature" => {
            SymbolKind::Function
        }
        "method_definition" | "abstract_method_signature" => SymbolKind::Method,
        "variable_declarator" => {
            let value = node.child_by_field_name("value").map(|value| value.kind());
            match value {
                Some("arrow_function" | "function_expression" | "generator_function") => {
                    SymbolKind::Function
                }
                _ => SymbolKind::Constant,
            }
        }
        _ => return None,
    };
    let name = text(node.child_by_field_name("name")?, source).to_owned();
    Some((kind, name))
}
