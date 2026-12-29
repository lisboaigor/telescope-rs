//! What a module says about itself: its description and what it offers.

use std::path::{Path, PathBuf};

use crate::imports::offers;
use crate::model::{FileId, Folder, Languages, Module, SourceFile, SymbolKind};
use crate::{languages, manifest, source};

/// Fills what only the content of the files says: [`Module::summary`],
/// [`Module::main`], [`Module::programs`] and [`Module::offers`].
#[must_use]
pub fn describe(
    root: &Path,
    languages: &Languages,
    module: Module,
    folders: &[Folder],
    files: &[SourceFile],
) -> Module {
    let folder = &folders[module.root.0 as usize].path;
    let main = main_file(languages, folder, files);
    let source = main.and_then(|file| {
        let bytes = std::fs::read(root.join(&file.path)).ok()?;
        Some((file.language, String::from_utf8_lossy(&bytes).into_owned()))
    });
    let summary = declared(languages, &root.join(folder))
        .or_else(|| readme(&root.join(folder)))
        .or_else(|| source.as_ref().and_then(|(_, source)| inner_doc(source)));
    let offers = source.map_or_else(Vec::new, |(language, source)| {
        if languages::of(languages, language).is_none() {
            return offers::extract(language, &source);
        }
        let outline = source::analyze(languages, Some(language), &source).outline;
        let offered = outline
            .into_iter()
            .filter(|item| item.is_public && item.depth == 0 && item.kind != SymbolKind::Constant);
        offered.map(|item| item.name).collect()
    });
    Module {
        summary,
        main: main.map(|file| file.id),
        programs: programs(root, folder, files),
        offers,
        ..module
    }
}

/// The file that stands for the module.
fn main_file<'a>(
    languages: &Languages,
    folder: &Path,
    files: &'a [SourceFile],
) -> Option<&'a SourceFile> {
    ["src", ""]
        .iter()
        .flat_map(|inner| {
            [
                "lib.rs",
                "mod.rs",
                "index.ts",
                "index.tsx",
                "main.rs",
                "main.ts",
                "index.js",
                "index.jsx",
                "main.js",
            ]
            .map(|name| folder.join(inner).join(name))
        })
        // `src/net/` may have its module in `src/net.rs`.
        .chain([folder.with_extension("rs")])
        .find_map(|path: PathBuf| {
            let index = files.binary_search_by(|file| file.path.cmp(&path)).ok()?;
            Some(&files[index])
        })
        .or_else(|| described_main(languages, folder, files))
}

/// The first of the files that a described language calls important.
fn described_main<'a>(
    languages: &Languages,
    folder: &Path,
    files: &'a [SourceFile],
) -> Option<&'a SourceFile> {
    let inner = folder.join("src");
    let own = files.iter().filter(|file| {
        let parent = file.path.parent();
        parent == Some(folder) || parent == Some(&inner)
    });
    let ranked = own.filter_map(|file| {
        let main = &languages::of(languages, file.language)?.main;
        let name = file.path.file_name();
        let stem = file.path.file_stem();
        let is_it = |main: &String| {
            [name, stem]
                .iter()
                .any(|name| name.is_some_and(|name| *name == **main))
        };
        Some((main.iter().position(is_it)?, file))
    });
    Some(ranked.min_by_key(|&(rank, _)| rank)?.1)
}

/// Files of the programs in the manifest: `[[bin]]` with a path, or `bin`.
fn programs(root: &Path, folder: &Path, files: &[SourceFile]) -> Vec<FileId> {
    let cargo = manifest::cargo(&root.join(folder)).into_iter();
    let npm = manifest::npm(&root.join(folder)).and_then(|manifest| manifest.bin);
    let npm = match npm {
        Some(serde_json::Value::String(path)) => vec![path],
        Some(serde_json::Value::Object(paths)) => paths
            .into_iter()
            .filter_map(|(_, path)| path.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    let mut programs: Vec<_> = cargo
        .flat_map(|manifest| manifest.bin)
        .filter_map(|bin| bin.path)
        .chain(npm)
        .filter_map(|path| {
            let path = folder.join(path.strip_prefix("./").unwrap_or(&path));
            let index = files.binary_search_by(|file| file.path.cmp(&path)).ok()?;
            Some(files[index].id)
        })
        .collect();
    programs.sort_unstable();
    programs.dedup();
    programs
}

/// `description` of the manifest.
fn declared(languages: &Languages, folder: &Path) -> Option<String> {
    let cargo = manifest::cargo(folder)
        .and_then(|manifest| manifest.package)
        .and_then(|package| package.description);
    let text = match cargo {
        Some(toml::Value::String(text)) => Some(text),
        // `description.workspace = true`.
        _ => manifest::npm(folder)
            .and_then(|manifest| manifest.description)
            .or_else(|| {
                let (manifest, path) = manifest::described(languages, folder)?;
                let text = std::fs::read_to_string(path).ok()?;
                Some(manifest.summary.as_ref()?.find(&text, "text")?.to_owned())
            }),
    }?;
    Some(tidy(&text)).filter(|text| !text.is_empty())
}

/// First paragraph of the `README.md`, past titles, images and markup.
fn readme(folder: &Path) -> Option<String> {
    let text = std::fs::read_to_string(folder.join("README.md")).ok()?;
    let is_prose = |line: &str| {
        let line = line.trim();
        !line.is_empty() && !line.starts_with(['#', '<', '!', '[', '|', '=', '-', '>', '`'])
    };
    let paragraph: Vec<&str> = text
        .lines()
        .skip_while(|line| !is_prose(line))
        .take_while(|line| !line.trim().is_empty())
        .collect();
    Some(tidy(&paragraph.join(" "))).filter(|text| !text.is_empty())
}

/// First paragraph of the `//!` comments.
fn inner_doc(source: &str) -> Option<String> {
    let paragraph: Vec<&str> = source
        .lines()
        .skip_while(|line| line.trim().is_empty())
        .map_while(|line| line.trim().strip_prefix("//!"))
        .map(str::trim)
        .skip_while(|line| line.is_empty())
        .take_while(|line| !line.is_empty())
        .collect();
    Some(tidy(&paragraph.join(" "))).filter(|text| !text.is_empty())
}

/// Single spaces, without the marks of Markdown.
fn tidy(text: &str) -> String {
    let text = text.replace(['`', '*'], "");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_paragraph_of_the_comments_counts() {
        let source = "\n//! Reads\n//! `carts`.\n//!\n//! More.\nuse a::B;";
        assert_eq!(inner_doc(source).as_deref(), Some("Reads carts."));
        assert_eq!(inner_doc("use a::B;\n//! late"), None);
    }
}
