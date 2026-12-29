//! Finds the files that the imports of a described language lead to. The rules are in
//! `docs/languages.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use crate::languages;
use crate::model::{Description, FileId, ImportTarget, Imports, Languages, Package, SourceFile};
use crate::syntax::plain::Uses;

/// A name in more files than this says nothing about which one is used.
const MOST_FILES: usize = 3;

/// Every file, by what an import may call it.
#[derive(Debug, Default)]
pub(super) struct Index<'a> {
    files: &'a [SourceFile],
    /// Name of the root folder.
    root: String,
    /// By the whole path.
    paths: HashMap<&'a Path, FileId>,
    /// By the last part of the path, without the extension and as in [`plain_name`].
    stems: HashMap<String, Vec<FileId>>,
    /// Folders of the project.
    folders: HashSet<&'a Path>,
    /// Who declares each name, by family and package.
    packages: HashMap<(String, String), BTreeMap<&'a str, Vec<FileId>>>,
    /// Folder of each prefix, by family.
    prefixes: HashMap<String, BTreeMap<String, PathBuf>>,
}

/// Where the imports of a file lead.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub files: BTreeSet<FileId>,
    pub libraries: BTreeSet<String>,
    pub unresolved: u32,
}

/// Lower case and without `_` and `-`: `CartItem` may be in `cart_item`.
fn plain_name(text: &str) -> String {
    let letters = text.chars().filter(|char| !matches!(char, '_' | '-'));
    letters.flat_map(char::to_lowercase).collect()
}

fn family<'a>(description: &'a Description, package: &'a Package) -> &'a str {
    package.family.as_deref().unwrap_or(&description.name)
}

/// Package of a file, with dots between its parts.
fn package_of(description: &Description, path: &Path, uses: &Uses) -> String {
    let by_path = description.package.as_ref().and_then(|package| {
        let pattern = package.path.as_ref()?;
        Some(pattern.find(path.to_str()?, "name")?.to_owned())
    });
    let name = uses.package.clone().or(by_path).unwrap_or_default();
    parts(&name).join(".")
}

fn parts(text: &str) -> Vec<&str> {
    let parts = text.split(['.', '\\', '/', ':']);
    parts
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

/// Reads what the imports need to know about the whole project. `uses[i]` is about `files[i]`.
pub(super) fn index<'a>(
    root: &Path,
    languages: &Languages,
    files: &'a [SourceFile],
    uses: &'a [Option<&'a Uses>],
) -> Index<'a> {
    let mut index = Index {
        files,
        root: root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        ..Index::default()
    };
    for (file, uses) in files.iter().zip(uses) {
        index.paths.insert(&file.path, file.id);
        if let Some(stem) = file.path.file_stem().and_then(OsStr::to_str) {
            index
                .stems
                .entry(plain_name(stem))
                .or_default()
                .push(file.id);
        }
        index.folders.extend(file.path.ancestors().skip(1));
        let (Some(uses), Some(description)) = (uses, languages::of(languages, file.language))
        else {
            continue;
        };
        let Some(package) = &description.package else {
            continue;
        };
        let family = family(description, package);
        let key = (family.to_owned(), package_of(description, &file.path, uses));
        let names = index.packages.entry(key).or_default();
        for name in &uses.declares {
            let files = names.entry(name).or_default();
            if files.last() != Some(&file.id) {
                files.push(file.id);
            }
        }
    }
    for description in &languages.added {
        let Some(package) = &description.package else {
            continue;
        };
        let Some(prefix) = &package.prefix else {
            continue;
        };
        let manifest = description
            .manifests
            .iter()
            .find(|manifest| manifest.file == *prefix);
        let Some(name) = manifest.and_then(|manifest| manifest.name.as_ref()) else {
            continue;
        };
        let prefixes = index.folders.iter().filter_map(|folder| {
            let text = std::fs::read_to_string(root.join(folder).join(prefix)).ok()?;
            Some((name.find(&text, "name")?.to_owned(), folder.to_path_buf()))
        });
        let prefixes: Vec<_> = prefixes.collect();
        let own = index
            .prefixes
            .entry(family(description, package).to_owned());
        own.or_default().extend(prefixes);
    }
    index
}

/// Files that `file` uses.
pub(super) fn resolve(
    index: &Index<'_>,
    description: &Description,
    file: &SourceFile,
    uses: &Uses,
) -> Found {
    let mut found = Found::default();
    for (rule, path, names) in &uses.imports {
        let Some(rule) = description.imports.get(*rule) else {
            continue;
        };
        let targets = match rule.to {
            ImportTarget::File => file_named(index, file, path).map(|file| vec![file]),
            ImportTarget::Module => module(index, file, rule, path, names),
            ImportTarget::Package => package(index, description, rule, uses, path, names),
            ImportTarget::Guess => {
                found.files.extend(guess(index, file, path, names));
                continue;
            }
        };
        match targets {
            Some(files) => found.files.extend(files),
            None => {
                found.unresolved += 1;
                let library = description.library.as_ref();
                let library = library.and_then(|library| library.find(path, "name"));
                found.libraries.extend(library.map(str::to_owned));
            }
        }
    }
    if let Some(package) = &description.package {
        let own = package_of(description, &file.path, uses);
        let family = family(description, package);
        let mut own = own.as_str();
        loop {
            // A name of its own hides those of the others.
            let words = uses.words.iter();
            let words = words.filter(|word| !uses.declares.contains(word));
            found.files.extend(declaring(index, family, own, words));
            match own.rsplit_once('.') {
                Some((outer, _)) if package.sees_parents => own = outer,
                _ => break,
            }
        }
    }
    found.files.remove(&file.id);
    found
}

fn declaring<'a>(
    index: &Index<'_>,
    family: &str,
    package: &str,
    words: impl Iterator<Item = &'a String>,
) -> Vec<FileId> {
    let Some(names) = index.packages.get(&(family.to_owned(), package.to_owned())) else {
        return Vec::new();
    };
    let files = words.filter_map(|word| names.get(word.as_str()));
    let files = files.filter(|files| files.len() <= MOST_FILES);
    files.flatten().copied().collect()
}

/// `None` if there is no such package in the project.
fn package(
    index: &Index<'_>,
    description: &Description,
    rule: &Imports,
    uses: &Uses,
    path: &str,
    names: &[String],
) -> Option<Vec<FileId>> {
    let family = family(description, description.package.as_ref()?);
    let mut folder = None;
    for (prefix, place) in index.prefixes.get(family).into_iter().flatten() {
        let inner = path.strip_prefix(prefix.as_str());
        let inner = inner.filter(|inner| inner.is_empty() || inner.starts_with(&rule.separator));
        // The longest prefix is the closest manifest.
        if let Some(inner) = inner
            && folder
                .as_ref()
                .is_none_or(|(length, _)| *length < prefix.len())
        {
            folder = Some((prefix.len(), format!("{}/{inner}", place.display())));
        }
    }
    let path = folder.as_ref().map_or(path, |(_, path)| path);
    let parts = parts(path);
    let has = |length: usize| {
        let key = (family.to_owned(), parts[..length].join("."));
        index.packages.contains_key(&key)
    };
    let length = (0..=parts.len()).rev().find(|&length| has(length))?;
    let package = parts[..length].join(".");
    let named: Vec<String> = match parts.get(length) {
        Some(name) => vec![(*name).to_owned()],
        None => names.to_vec(),
    };
    if named.is_empty() {
        let used = uses.words.iter().chain(&uses.members);
        return Some(declaring(index, family, &package, used));
    }
    // A package always exists at the root, and that alone does not make the import one of its
    // names.
    let files = declaring(index, family, &package, named.iter());
    (length > 0 || !files.is_empty()).then_some(files)
}

/// The path from the folder of `file` or, if there is nothing there, the end of the path of some
/// file.
fn file_named(index: &Index<'_>, file: &SourceFile, path: &str) -> Option<FileId> {
    let path = path.trim_start_matches('/');
    let own = file.path.extension().unwrap_or_default().to_string_lossy();
    let names = [path.to_owned(), format!("{path}.{own}")];
    let folder = file.path.parent().unwrap_or(Path::new(""));
    let close = names.iter().find_map(|name| {
        let path = normalized(&folder.join(name))?;
        index.paths.get(path.as_path()).copied()
    });
    close.or_else(|| {
        if path.starts_with("..") {
            return None;
        }
        let path = path.trim_start_matches("./");
        let stem = plain_name(Path::new(path).file_stem()?.to_str()?);
        let same = index.stems.get(&stem)?.iter().copied();
        let same = same.filter(|&id| {
            let other = path_of(index, id);
            names
                .iter()
                .any(|name| other.ends_with(name.trim_start_matches("./")))
        });
        closest(index, file, same)
    })
}

/// The one whose folder has the most in common with the folder of `file`.
fn closest(
    index: &Index<'_>,
    file: &SourceFile,
    others: impl Iterator<Item = FileId>,
) -> Option<FileId> {
    others.min_by_key(|&other| {
        let path = path_of(index, other);
        let common = path.components().zip(file.path.components());
        let common = common.take_while(|(a, b)| a == b).count();
        (Reverse(common), path.components().count(), other)
    })
}

fn path_of<'a>(index: &Index<'a>, file: FileId) -> &'a Path {
    &index.files[file.0 as usize].path
}

/// Files of `a.b`, and of the names taken from it that are files too. Looks in the folders above
/// the file, and in their `src`.
fn module(
    index: &Index<'_>,
    file: &SourceFile,
    rule: &Imports,
    path: &str,
    names: &[String],
) -> Option<Vec<FileId>> {
    let separator = rule.separator.as_str();
    let inner = path.trim_start_matches(separator);
    let ups = (path.len() - inner.len()) / separator.len().max(1);
    let inner: PathBuf = inner.split(separator).map(str::trim).collect();
    // When only the folder of a package was opened, its files still call it by its name.
    let of_root = inner.strip_prefix(&index.root).ok();
    let of_root = of_root.filter(|_| ups == 0 && own_file(index, file, Path::new("")).is_some());
    let is_root = of_root.is_some();
    let inner = of_root.map_or(inner.clone(), Path::to_path_buf);
    let folders: Vec<PathBuf> = if ups > 0 {
        let folder = file.path.ancestors().nth(ups)?;
        vec![folder.to_path_buf()]
    } else if is_root {
        vec![PathBuf::new()]
    } else {
        let above = file.path.ancestors().skip(1);
        // What is beside the file inside of a package is only found with a separator at the start.
        let is_package = |folder: &Path| own_file(index, file, folder).is_some();
        let above = above.filter(|folder| !is_package(folder));
        above
            .flat_map(|folder| [folder.to_path_buf(), folder.join("src")])
            .collect()
    };
    folders.iter().find_map(|folder| {
        let base = folder.join(&inner);
        let mut files = Vec::new();
        let mut is_whole = names.is_empty();
        for name in names {
            match module_file(index, file, &base.join(name)) {
                Some(file) => files.push(file),
                None => is_whole = true,
            }
        }
        if is_whole {
            files.extend(module_file(index, file, &base));
        }
        let is_folder = !inner.as_os_str().is_empty() && index.folders.contains(base.as_path());
        (is_folder || !files.is_empty()).then_some(files)
    })
}

/// The file of a module: with its name, or the one that stands for the folder with its name.
fn module_file(index: &Index<'_>, file: &SourceFile, path: &Path) -> Option<FileId> {
    let own = file.path.extension()?.to_str()?;
    let name = path.file_name().and_then(OsStr::to_str);
    let named = name.map(|name| path.with_file_name(format!("{name}.{own}")));
    let named = named.and_then(|path| index.paths.get(path.as_path()).copied());
    named.or_else(|| own_file(index, file, path))
}

/// The file that stands for a folder, such as `__init__.py` or `init.lua`.
fn own_file(index: &Index<'_>, file: &SourceFile, folder: &Path) -> Option<FileId> {
    let own = file.path.extension()?.to_str()?;
    ["__init__", "init", "index", "mod"]
        .iter()
        .find_map(|name| {
            let path = folder.join(format!("{name}.{own}"));
            index.paths.get(path.as_path()).copied()
        })
}

/// Anything of the project that the text may be about.
fn guess(index: &Index<'_>, file: &SourceFile, path: &str, names: &[String]) -> Vec<FileId> {
    if names.is_empty() {
        return guess_one(index, file, path).into_iter().collect();
    }
    let names = names.iter().map(|name| format!("{path}.{name}"));
    let found: Vec<_> = names
        .filter_map(|path| guess_one(index, file, &path))
        .collect();
    if found.is_empty() {
        return guess_one(index, file, path).into_iter().collect();
    }
    found
}

fn guess_one(index: &Index<'_>, file: &SourceFile, text: &str) -> Option<FileId> {
    // `package:app/cart.dart`.
    let text = text.split_once(':').map_or(text, |(start, rest)| {
        if rest.starts_with(':') {
            text
        } else if start.len() > 1 {
            rest
        } else {
            text
        }
    });
    let folder = file.path.parent().unwrap_or(Path::new(""));
    let own = file.path.extension()?;
    let written = Path::new(text);
    let has_extension = written.extension().is_some_and(|extension| {
        let mut files = index.files.iter().take(1).chain([file]);
        extension == own || files.any(|file| file.path.extension() == Some(extension))
    });
    if text.contains('/') || has_extension {
        let near = normalized(&folder.join(text));
        let near = near.and_then(|near| {
            let named = append(&near, own);
            let paths = [near, named];
            paths
                .iter()
                .find_map(|path| index.paths.get(path.as_path()).copied())
        });
        if near.is_some() || text.starts_with('.') {
            return near;
        }
    }
    let whole = if has_extension {
        written.with_extension("")
    } else {
        written.to_path_buf()
    };
    let parts: Vec<String> = parts(whole.to_str()?).into_iter().map(plain_name).collect();
    let last = parts.last()?;
    let same = index.stems.get(last)?.iter().copied();
    let alike = same.filter_map(|id| {
        let path = path_of(index, id);
        if path.extension() != Some(own) || id == file.id {
            return None;
        }
        let folders = path.parent()?.components().rev();
        let folders = folders
            .filter_map(|part| part.as_os_str().to_str())
            .map(plain_name);
        let above = parts.iter().rev().skip(1);
        let count = above.zip(folders).take_while(|(a, b)| **a == *b).count();
        Some((id, count))
    });
    let alike: Vec<_> = alike.collect();
    let most = alike.iter().map(|&(_, count)| count).max()?;
    // Only the last name is too little to go by, unless it is all there is.
    let is_enough = most > 0 || parts.len() == 1 || has_extension;
    let best = alike.iter().filter(|&&(_, count)| count == most);
    closest(index, file, best.filter(|_| is_enough).map(|&(id, _)| id))
}

fn append(path: &Path, extension: &OsStr) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(".");
    path.push(extension);
    path.into()
}

/// The path without `.` and `..`. `None` if it leaves the project.
fn normalized(path: &Path) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if !clean.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(clean)
}
