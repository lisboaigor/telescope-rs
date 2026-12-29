//! TypeScript imports: `import`, `export … from`, `import()` and `require()` with
//! fixed text. `import type` counts too.

use tree_sitter::Node;

use super::RawImport;
use crate::model::Language;
use crate::syntax::{nodes_with, parse, text};

/// Extracts the imports. `language` chooses the grammar (`.ts` or `.tsx`).
#[must_use]
pub fn extract(language: Language, source: &str) -> Vec<RawImport> {
    let Some(tree) = parse(language, source) else {
        return Vec::new();
    };
    nodes_with(&tree, source, &["import", "export", "require"])
        .filter_map(|node| match node.kind() {
            "import_statement" | "export_statement" | "import_require_clause" => {
                node.child_by_field_name("source")
            }
            "call_expression" => call_argument(node, source),
            _ => None,
        })
        .filter_map(|node| fixed_text(node, source))
        .map(|specifier| RawImport::Specifier(specifier.to_owned()))
        .collect()
}

/// First argument of `import(…)` or `require(…)`.
fn call_argument<'t>(call: Node<'t>, source: &str) -> Option<Node<'t>> {
    let function = call.child_by_field_name("function")?;
    if !matches!(text(function, source), "import" | "require") {
        return None;
    }
    let arguments = call.child_by_field_name("arguments")?;
    arguments
        .named_children(&mut arguments.walk())
        .find(|argument| argument.kind() != "comment")
}

/// Content of a string, or of a template without `${…}`.
fn fixed_text<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    let is_fixed = match node.kind() {
        "string" => true,
        "template_string" => node
            .named_children(&mut node.walk())
            .all(|child| child.kind() != "template_substitution"),
        _ => false,
    };
    let text = text(node, source);
    is_fixed.then(|| text.get(1..text.len() - 1)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn specifiers(language: Language, source: &str) -> Vec<String> {
        extract(language, source)
            .into_iter()
            .filter_map(|import| match import {
                RawImport::Specifier(text) => Some(text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_form_of_import_counts() {
        let source = r#"
            import a from './a';
            import type { B } from "./b";
            import './c';
            export * from './d';
            export { e } from './e';
            import f = require('./f');
            const g = require('./g');
            const h = async () => await import(/* webpackChunkName: "h" */ './h');
            const i = import(`./i`);
        "#;
        assert_eq!(
            specifiers(Language::TypeScript, source),
            [
                "./a", "./b", "./c", "./d", "./e", "./f", "./g", "./h", "./i"
            ]
        );
    }

    #[test]
    fn dynamic_paths_and_other_strings_do_not_count() {
        let source = "
            export const a = './a';
            load('./b');
            import(`./${name}`);
            import(name);
            require();
        ";
        assert_eq!(specifiers(Language::TypeScript, source), [""; 0]);
    }

    #[test]
    fn tsx_uses_its_own_grammar() {
        let source = "const A = () => <p>{x}</p>;\nexport { b } from './b';";
        assert_eq!(specifiers(Language::Tsx, source), ["./b"]);
    }
}
