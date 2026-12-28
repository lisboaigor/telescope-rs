//! What the program prints without opening the screen: exports and the check of the rules.

use std::fmt::Write;
use std::path::Path;

use telescope_rs_core::languages::LanguageError;
use telescope_rs_core::model::{Diff, FileId};
use telescope_rs_core::model::{Languages, ModuleId, Project};
use telescope_rs_core::query;
use telescope_rs_core::rules::{Rules, Violation};
use telescope_rs_core::trend::Week;

pub mod review;

/// The modules and their links as a Mermaid diagram, layer by layer.
#[must_use]
pub fn mermaid(project: &Project) -> String {
    let mut text = String::from("flowchart TD\n");
    // Writing to a `String` does not fail.
    for (index, layer) in project.layering.layers.iter().enumerate() {
        let _ = writeln!(text, "  subgraph layer{index}[\" \"]");
        for &module in layer {
            let name = &project.modules[module.0 as usize].name;
            let name = name.replace('"', "#quot;");
            let _ = writeln!(text, "    {}[\"{name}\"]", node(module));
        }
        text.push_str("  end\n");
    }
    for module in &project.modules {
        for link in query::module_links(project, module.id).uses {
            let (from, to) = (node(module.id), node(link.to));
            let _ = writeln!(text, "  {from} -->|{}| {to}", link.weight);
        }
    }
    text
}

fn node(module: ModuleId) -> String {
    format!("m{}", module.0)
}

/// One line for each forbidden import and a last one with the count.
#[must_use]
pub fn violations(project: &Project, rules: &Rules, violations: &[Violation]) -> String {
    let path =
        |file: telescope_rs_core::model::FileId| project.files[file.0 as usize].path.display();
    let mut text = String::new();
    for violation in violations {
        let rule = &rules.forbid[violation.rule];
        let (from, to) = (path(violation.from), path(violation.to));
        let reason = rule.because.as_deref().map(|text| format!(" ({text})"));
        let reason = reason.unwrap_or_default();
        let _ = writeln!(
            text,
            "{from} imports {to}: {} may not import {}{reason}",
            rule.from,
            rule.to.join(", ")
        );
    }
    let rules = crate::names::count(rules.forbid.len(), "rule");
    let found = crate::names::count(violations.len(), "forbidden import");
    let _ = writeln!(text, "{rules} checked · {found}");
    text
}
/// The languages that are read, one in each line.
#[must_use]
pub fn languages(folder: &Path, languages: &Languages, invalid: &[LanguageError]) -> String {
    let mut lines = vec![
        "built in: Rust, TypeScript, JavaScript".to_owned(),
        format!("added, in {}:", folder.display()),
    ];
    lines.extend(languages.added.iter().map(|added| {
        let server = added.server.as_ref();
        let server = server.map_or(String::new(), |server| {
            format!(" · {}", server.command.join(" "))
        });
        format!("  {}: {}{server}", added.name, added.files.join(", "))
    }));
    if languages.added.is_empty() {
        lines.push("  none".to_owned());
    }
    lines.extend(invalid.iter().map(|error| format!("not used: {error}")));
    lines.push("any other language is read by what most of them have in common".to_owned());
    lines.join("\n")
}

/// What the branch adds of forbidden imports and cycles. In CI, each one also as an annotation
/// of GitHub, on its file.
#[must_use]
pub fn new_problems(project: &Project, diff: &Diff, in_ci: bool) -> String {
    let path = |file: FileId| project.files[file.0 as usize].path.display().to_string();
    let mut found = Vec::new();
    for violation in &diff.review.new_violations {
        let because = violation.because.as_deref();
        let because = because.map_or_else(String::new, |why| format!(" ({why})"));
        let text = format!("new forbidden import of {}{because}", path(violation.to));
        found.push((path(violation.from), text));
    }
    for cycle in &diff.review.new_cycles {
        let files: Vec<String> = cycle.iter().map(|&file| path(file)).collect();
        let first = files.first().cloned().unwrap_or_default();
        found.push((first, format!("new cycle: {}", files.join(", "))));
    }
    let mut text = String::new();
    for (file, problem) in &found {
        if in_ci {
            let _ = writeln!(text, "::error file={file}::{problem}");
        }
        let _ = writeln!(text, "{file}: {problem}");
    }
    let count = crate::names::count(found.len(), "new problem");
    let _ = writeln!(text, "{count} since {}", diff.base);
    text
}

/// A line for each week, the oldest first.
#[must_use]
pub fn trend(weeks: &[Week]) -> String {
    let mut text =
        "weeks ago  commit    files   lines  long files  repeated  in cycles\n".to_owned();
    for week in weeks {
        let _ = writeln!(
            text,
            "{:>9}  {:8}  {:>5}  {:>6}  {:>10}  {:>8}  {:>9}",
            week.ago,
            week.commit,
            week.files,
            week.lines,
            week.long_files,
            week.repeated,
            week.in_cycles
        );
    }
    text
}
