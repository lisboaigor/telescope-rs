//! Finds the imports by static analysis, with tree-sitter.
//!
//! LSP does not deliver the whole import graph, and opening every file in it
//! would be slow. That is why this part depends on no server (ADR 0002).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::languages;
use crate::model::{FileId, ImportGraph, Language, Languages, SourceFile};
use crate::syntax::plain::{self, Uses};

mod added;
pub mod offers;
pub mod resolve;
pub mod rust;
pub mod typescript;

/// An import as written in the code, before knowing the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawImport {
    /// Rust `mod name;`: points to another file.
    RustModule(String),
    /// Path of a `use`, already opened: `use a::{b, c}` becomes two. `self` and
    /// `super` are relative to the file, even inside an inline module.
    RustPath(Vec<String>),
    /// Path written in the middle of the code, as in `other::run()`. It is a guess:
    /// the first name may also be something a `use` brought, so not finding the file
    /// does not count as unresolved.
    RustQualified(Vec<String>),
    /// Quoted text of `import`, `export … from`, `import()` or `require()`.
    Specifier(String),
}

/// Who a file uses, before knowing the files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading(Read);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Read {
    /// Of a language with a grammar here.
    Imports(Vec<RawImport>),
    /// Of a described one.
    Uses(Uses),
}

/// Paths relative to the root that an import may mean, from most to least
/// likely. The first one that exists in the project wins.
pub type Candidates = Vec<PathBuf>;

/// How many files are read between two progress reports.
const PROGRESS_STEP: usize = 100;

/// Imports of a file, in a language with a grammar here. Code with syntax errors returns whatever it can.
#[must_use]
pub fn extract(language: Language, source: &str) -> Vec<RawImport> {
    match language {
        Language::Rust => rust::extract(source),
        Language::TypeScript | Language::Tsx | Language::JavaScript => {
            typescript::extract(language, source)
        }
        Language::Added(_) | Language::Unknown => Vec::new(),
    }
}

/// Reads the files, split across the CPU cores, and extracts the imports of each
/// one. The result follows the order of `files`. `progress` receives how many
/// files were read so far.
#[must_use]
pub fn extract_all(
    root: &Path,
    languages: &Languages,
    files: &[SourceFile],
    progress: impl Fn(usize) + Sync,
) -> Vec<Reading> {
    let done = AtomicUsize::new(0);
    let raw = map_in_parallel(files, |file| {
        let imports = extract_file(root, languages, file);
        let read = done.fetch_add(1, Ordering::Relaxed) + 1;
        if read.is_multiple_of(PROGRESS_STEP) {
            progress(read);
        }
        imports
    });
    progress(files.len());
    raw
}

/// Applies `task` to every item, split across the CPU cores. The result follows the
/// order of `items`.
pub(crate) fn map_in_parallel<T: Sync, R: Send>(
    items: &[T],
    task: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    // Each thread takes the next item when it is done with one: a few huge files would
    // unbalance any fixed split.
    let take = || {
        let index = next.fetch_add(1, Ordering::Relaxed);
        Some((index, items.get(index)?))
    };
    let work = || {
        std::iter::from_fn(take)
            .map(|(index, item)| (index, task(item)))
            .collect::<Vec<_>>()
    };
    let threads = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(items.len());
    let mut done: Vec<(usize, R)> = thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads
            .into_iter()
            .flat_map(|thread| match thread.join() {
                Ok(done) => done,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

/// Links the files. `read[i]` is about `files[i]`.
#[must_use]
pub fn build_graph(
    root: &Path,
    languages: &Languages,
    files: &[SourceFile],
    read: &[Reading],
) -> ImportGraph {
    let packages = resolve::read_packages(root, files);
    let ids: HashMap<&Path, FileId> = files
        .iter()
        .map(|file| (file.path.as_path(), file.id))
        .collect();
    let uses = read.iter().map(|read| match &read.0 {
        Read::Uses(uses) => Some(uses),
        Read::Imports(_) => None,
    });
    let uses: Vec<_> = uses.collect();
    let index = added::index(root, languages, files, &uses);

    let pairs: Vec<_> = files.iter().zip(read).collect();
    let resolved = map_in_parallel(&pairs, |(file, read)| match &read.0 {
        Read::Imports(raw) => resolve_file(&packages, &ids, file, raw),
        Read::Uses(uses) => match languages::of(languages, file.language) {
            Some(description) => {
                let found = added::resolve(&index, description, file, uses);
                Resolved {
                    used: found.files.clone(),
                    imports: found.files,
                    children: BTreeSet::new(),
                    external: found.libraries,
                    unresolved: found.unresolved,
                }
            }
            None => Resolved::default(),
        },
    });

    let mut graph = ImportGraph {
        imports: Vec::with_capacity(files.len()),
        importers: vec![Vec::new(); files.len()],
        declared: Vec::with_capacity(files.len()),
        children: Vec::with_capacity(files.len()),
        unresolved: Vec::with_capacity(files.len()),
        external: Vec::with_capacity(files.len()),
    };
    for (file, resolved) in files.iter().zip(resolved) {
        // Files come in ascending id order, so `importers` ends up sorted too.
        for target in &resolved.imports {
            graph.importers[target.0 as usize].push(file.id);
        }
        let declared = resolved.imports.difference(&resolved.used);
        graph.declared.push(declared.copied().collect());
        graph.children.push(resolved.children.into_iter().collect());
        graph.imports.push(resolved.imports.into_iter().collect());
        graph.unresolved.push(resolved.unresolved);
        graph.external.push(resolved.external.into_iter().collect());
    }
    graph
}

/// Where the imports of a file lead.
#[derive(Default)]
struct Resolved {
    imports: BTreeSet<FileId>,
    /// Files it declares with `mod name;`.
    children: BTreeSet<FileId>,
    /// The imports that are more than a `mod name;`.
    used: BTreeSet<FileId>,
    external: BTreeSet<String>,
    unresolved: u32,
}

fn resolve_file(
    packages: &resolve::Packages,
    ids: &HashMap<&Path, FileId>,
    file: &SourceFile,
    raw: &[RawImport],
) -> Resolved {
    let mut resolved = Resolved::default();
    for import in raw {
        let target = resolve::candidates(packages, &file.path, import)
            .iter()
            .find_map(|path| ids.get(path.as_path()));
        match target {
            Some(&target) if target == file.id => {}
            Some(&target) => {
                resolved.imports.insert(target);
                if matches!(import, RawImport::RustModule(_)) {
                    resolved.children.insert(target);
                } else {
                    resolved.used.insert(target);
                }
            }
            None => {
                let library = resolve::library(packages, &file.path, import);
                resolved.external.extend(library);
                if !matches!(import, RawImport::RustQualified(_)) {
                    resolved.unresolved += 1;
                }
            }
        }
    }
    resolved
}

fn extract_file(root: &Path, languages: &Languages, file: &SourceFile) -> Reading {
    let bytes = std::fs::read(root.join(&file.path)).unwrap_or_else(|error| {
        tracing::warn!(path = %file.path.display(), %error, "unreadable file");
        Vec::new()
    });
    read(languages, file.language, &String::from_utf8_lossy(&bytes))
}

/// The same, from a text that is already here.
pub(crate) fn read(languages: &Languages, language: Language, text: &str) -> Reading {
    Reading(match languages::of(languages, language) {
        Some(description) => Read::Uses(plain::uses(description, text)),
        None => Read::Imports(extract(language, text)),
    })
}
