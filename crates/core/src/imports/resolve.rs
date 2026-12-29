//! Turns the text of an import into candidate paths. The rules of each language
//! are in `docs/integrations.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use super::{Candidates, RawImport};
use crate::manifest::{self, TsConfig};
use crate::model::SourceFile;

/// What the manifests say about package names and path aliases. Every path is
/// relative to the project root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Packages {
    /// Name of the crate in the code, with `_` for `-`, and its folder.
    pub crates: HashMap<String, PathBuf>,
    /// Folders with a `Cargo.toml` that has `[package]`. Unlike `crates`, it keeps
    /// packages with repeated names.
    pub crate_folders: BTreeSet<PathBuf>,
    /// Names, as in the code, of the external crates each package declares.
    pub crate_dependencies: HashMap<PathBuf, BTreeSet<String>>,
    /// Name of the npm package in the workspace and its folder.
    pub npm: HashMap<String, PathBuf>,
    /// Aliases of each `tsconfig.json`, by its folder.
    pub ts_paths: HashMap<PathBuf, Vec<TsAlias>>,
}

/// An entry of `compilerOptions.paths`, or `baseUrl` as the pattern `*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsAlias {
    /// Text of the import, with at most one `*`.
    pub pattern: String,
    /// Paths relative to the project root, with the same `*`.
    pub targets: Vec<String>,
}

/// Where the crate of a file starts.
struct CrateRoot {
    /// Folder where the modules of the crate live.
    dir: PathBuf,
    /// Files that may be the root module, from most to least likely.
    files: Vec<PathBuf>,
}

/// Reads the manifests in the folders above `files`. An invalid manifest is
/// ignored with a warning. If a name repeats, the first in path order wins.
#[must_use]
pub fn read_packages(root: &Path, files: &[SourceFile]) -> Packages {
    let folders: BTreeSet<&Path> = files
        .iter()
        .flat_map(|file| file.path.ancestors().skip(1))
        .collect();

    let folders: Vec<&Path> = folders.into_iter().collect();
    let manifests = super::map_in_parallel(&folders, |folder| {
        let folder = root.join(folder);
        (
            manifest::cargo(&folder),
            manifest::npm(&folder),
            manifest::tsconfig(&folder),
        )
    });

    let mut packages = Packages::default();
    for (folder, (cargo, npm, tsconfig)) in folders.into_iter().zip(manifests) {
        if let Some(cargo) = cargo
            && let Some(package) = cargo.package
        {
            let name = cargo
                .lib
                .and_then(|lib| lib.name)
                .unwrap_or(package.name)
                .replace('-', "_");
            packages.crate_folders.insert(folder.to_path_buf());
            let dependencies = [
                cargo.dependencies,
                cargo.dev_dependencies,
                cargo.build_dependencies,
            ];
            let dependencies = dependencies.iter().flat_map(BTreeMap::keys);
            packages.crate_dependencies.insert(
                folder.to_path_buf(),
                dependencies.map(|name| name.replace('-', "_")).collect(),
            );
            packages
                .crates
                .entry(name)
                .or_insert_with(|| folder.to_path_buf());
        }
        if let Some(name) = npm.and_then(|npm| npm.name) {
            packages
                .npm
                .entry(name)
                .or_insert_with(|| folder.to_path_buf());
        }
        if let Some(config) = tsconfig {
            packages
                .ts_paths
                .insert(folder.to_path_buf(), aliases(folder, config));
        }
    }
    packages
}

/// Candidates for `import`, written in the file `from`. Empty if it can only be
/// an external library.
#[must_use]
pub fn candidates(packages: &Packages, from: &Path, import: &RawImport) -> Candidates {
    match import {
        RawImport::RustModule(name) => {
            let root = crate_root(packages, from);
            module_files(&module_dir(&root, from).join(name)).into()
        }
        RawImport::RustPath(path) | RawImport::RustQualified(path) => {
            rust_path(packages, from, path)
        }
        RawImport::Specifier(text) => specifier(packages, from, text),
    }
}

/// Library from outside the project that `import` points to. In Rust, only what the
/// manifest declares: the standard library and local names are not libraries.
#[must_use]
pub fn library(packages: &Packages, from: &Path, import: &RawImport) -> Option<String> {
    match import {
        RawImport::RustModule(_) => None,
        RawImport::RustPath(path) | RawImport::RustQualified(path) => {
            let declared = from
                .ancestors()
                .skip(1)
                .find_map(|folder| packages.crate_dependencies.get(folder))?;
            let name = path.first()?;
            let is_library = declared.contains(name) && !packages.crates.contains_key(name);
            is_library.then(|| name.clone())
        }
        RawImport::Specifier(text) => {
            let (name, _) = split_package(text);
            // Paths, aliases that lead nowhere and what comes with Node.
            let is_other = name.starts_with(['.', '/', '~', '#'])
                || name.starts_with("@/")
                || name.starts_with("node:");
            (!is_other && !packages.npm.contains_key(name)).then(|| name.to_owned())
        }
    }
}

fn rust_path(packages: &Packages, from: &Path, path: &[String]) -> Candidates {
    let Some((first, rest)) = path.split_first() else {
        return Vec::new();
    };
    let root = crate_root(packages, from);
    let module = module_dir(&root, from);
    match first.as_str() {
        "crate" => longest_prefix(&root.dir, rest).chain(root.files).collect(),
        "self" => longest_prefix(&module, rest)
            .chain([from.to_path_buf()])
            .collect(),
        "super" => {
            let ups = path
                .iter()
                .take_while(|segment| *segment == "super")
                .count();
            let Some(dir) = module
                .ancestors()
                .take_while(|dir| dir.starts_with(&root.dir))
                .nth(ups)
            else {
                return Vec::new();
            };
            let own_files = if dir == root.dir {
                root.files
            } else {
                module_files(dir).into()
            };
            longest_prefix(dir, &path[ups..]).chain(own_files).collect()
        }
        name => {
            let local = longest_prefix(&module, path);
            match packages.crates.get(name) {
                Some(folder) => {
                    let src = folder.join("src");
                    local
                        .chain(longest_prefix(&src, rest))
                        .chain(root_files(&src))
                        .collect()
                }
                None => local.collect(),
            }
        }
    }
}

/// Files for each prefix of `segments` below `dir`, the longest first: the last
/// segments are usually items inside the file.
fn longest_prefix(dir: &Path, segments: &[String]) -> impl Iterator<Item = PathBuf> {
    (1..=segments.len()).rev().flat_map(move |length| {
        let mut path = dir.to_path_buf();
        path.extend(&segments[..length]);
        module_files(&path)
    })
}

/// The two places where the module `dir` may be written.
fn module_files(dir: &Path) -> [PathBuf; 2] {
    [append(dir, ".rs"), dir.join("mod.rs")]
}

fn root_files(src: &Path) -> [PathBuf; 2] {
    [src.join("lib.rs"), src.join("main.rs")]
}

/// Folder where the child modules of the file `from` live.
fn module_dir(root: &CrateRoot, from: &Path) -> PathBuf {
    let is_folder_module = from.file_name().is_some_and(|name| name == "mod.rs");
    if is_folder_module || root.files.iter().any(|file| file == from) {
        from.parent().map(Path::to_path_buf).unwrap_or_default()
    } else {
        from.with_extension("")
    }
}

fn crate_root(packages: &Packages, from: &Path) -> CrateRoot {
    let package = from
        .ancestors()
        .skip(1)
        .find(|folder| packages.crate_folders.contains(*folder))
        .unwrap_or(Path::new(""));

    // Cargo's automatic targets: `tests/a.rs` or `tests/a/main.rs`.
    for target in ["src/bin", "tests", "examples", "benches"] {
        let dir = package.join(target);
        let Ok(inner) = from.strip_prefix(&dir) else {
            continue;
        };
        let mut components = inner.components();
        return match (components.next(), components.next()) {
            (Some(name), Some(_)) => {
                let dir = dir.join(name);
                CrateRoot {
                    files: vec![dir.join("main.rs"), dir.join("mod.rs")],
                    dir,
                }
            }
            _ => CrateRoot {
                dir,
                files: vec![from.to_path_buf()],
            },
        };
    }

    let src = package.join("src");
    let files = root_files(&src);
    if from.starts_with(&src) && !files.iter().any(|file| file == from) {
        return CrateRoot {
            dir: src,
            files: files.into(),
        };
    }
    // `lib.rs`, `main.rs`, `build.rs` and loose files are their own root.
    CrateRoot {
        dir: from.parent().map(Path::to_path_buf).unwrap_or_default(),
        files: vec![from.to_path_buf()],
    }
}

fn specifier(packages: &Packages, from: &Path, text: &str) -> Candidates {
    let folder = from.parent().unwrap_or(Path::new(""));
    if matches!(text.split('/').next(), Some("." | "..")) {
        return normalize(&folder.join(text))
            .map(|path| ts_files(&path))
            .unwrap_or_default();
    }

    let aliased = from
        .ancestors()
        .skip(1)
        .find_map(|folder| packages.ts_paths.get(folder))
        .into_iter()
        .flatten()
        .filter_map(|alias| Some((alias, match_pattern(&alias.pattern, text)?)))
        .flat_map(|(alias, matched)| {
            alias
                .targets
                .iter()
                .map(move |target| target.replacen('*', matched, 1))
        })
        .filter_map(|target| normalize(Path::new(&target)));
    let mut candidates: Candidates = aliased.flat_map(|path| ts_files(&path)).collect();

    let (name, inner) = split_package(text);
    if let Some(package) = packages.npm.get(name) {
        match inner {
            None => candidates.extend(
                [package.join("src/index"), package.join("index")]
                    .iter()
                    .flat_map(|path| ts_files(path)),
            ),
            Some(inner) => {
                candidates.extend(
                    normalize(&package.join(inner))
                        .iter()
                        .flat_map(|path| ts_files(path)),
                );
            }
        }
    }
    candidates
}

/// Splits `@scope/package/inner/path` into the package and the inner path.
fn split_package(text: &str) -> (&str, Option<&str>) {
    let slash = if text.starts_with('@') { 1 } else { 0 };
    match text.match_indices('/').nth(slash) {
        Some((index, _)) => (&text[..index], Some(&text[index + 1..])),
        None => (text, None),
    }
}

/// Files that `path`, written whole, without an extension or with the compiled one, may be.
fn ts_files(path: &Path) -> Vec<PathBuf> {
    let compiled: &[&str] = match path.extension().and_then(|extension| extension.to_str()) {
        Some("js") => &["ts", "tsx"],
        Some("jsx") => &["tsx"],
        Some("mjs") => &["mts"],
        Some("cjs") => &["cts"],
        // With `allowImportingTsExtensions`, the path is already the file.
        Some("ts" | "tsx" | "mts" | "cts") => return vec![path.to_path_buf()],
        _ => &[],
    };
    compiled
        .iter()
        .map(|extension| path.with_extension(extension))
        // JavaScript, or a style.
        .chain([path.to_path_buf()])
        .chain(
            [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"]
                .map(|suffix| append(path, suffix)),
        )
        .chain(["index.ts", "index.tsx", "index.js", "index.jsx"].map(|index| path.join(index)))
        .collect()
}

/// Aliases of a `tsconfig.json`, from the most specific to the least.
fn aliases(folder: &Path, config: TsConfig) -> Vec<TsAlias> {
    let options = config.compiler_options;
    let base = folder.join(options.base_url.as_deref().unwrap_or_default());
    let target = |path: &str| base.join(path).to_string_lossy().into_owned();

    let mut aliases: Vec<_> = options
        .paths
        .into_iter()
        .map(|(pattern, targets)| TsAlias {
            targets: targets.iter().map(|path| target(path)).collect(),
            pattern,
        })
        .collect();
    aliases.sort_by_key(|alias| {
        let prefix = alias.pattern.find('*');
        (prefix.is_some(), Reverse(prefix))
    });
    if options.base_url.is_some() {
        aliases.push(TsAlias {
            pattern: "*".into(),
            targets: vec![target("*")],
        });
    }
    aliases
}

/// What the `*` of `pattern` stands for in `text`. `None` if it does not match.
fn match_pattern<'a>(pattern: &str, text: &'a str) -> Option<&'a str> {
    match pattern.split_once('*') {
        Some((prefix, suffix)) => text.strip_prefix(prefix)?.strip_suffix(suffix),
        None => (pattern == text).then_some(""),
    }
}

/// Resolves `.` and `..` without touching the disk. `None` if the path leaves the
/// project.
fn normalize(path: &Path) -> Option<PathBuf> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return None;
                }
            }
            Component::Normal(name) => normalized.push(name),
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(normalized)
}

/// Adds a suffix to the last segment, keeping any dots it already has.
fn append(path: &Path, suffix: &str) -> PathBuf {
    let mut path = OsString::from(path);
    path.push(suffix);
    path.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// First candidate among the files that exist.
    fn resolve(packages: &Packages, files: &[&str], from: &str, import: &RawImport) -> String {
        candidates(packages, Path::new(from), import)
            .iter()
            .find_map(|path| files.iter().find(|file| Path::new(file) == path))
            .map_or_else(|| "-".into(), |file| (*file).to_owned())
    }

    fn rust(path: &str) -> RawImport {
        match path.strip_prefix("mod ") {
            Some(name) => RawImport::RustModule(name.into()),
            None => RawImport::RustPath(path.split("::").map(str::to_owned).collect()),
        }
    }

    #[test]
    fn rust_rules() {
        let packages = Packages {
            crates: HashMap::from([("a".into(), "a".into()), ("b_c".into(), "b".into())]),
            crate_folders: BTreeSet::from(["a".into(), "b".into()]),
            ..Packages::default()
        };
        let files = [
            "a/build.rs",
            "a/src/bin/tool.rs",
            "a/src/lib.rs",
            "a/src/net.rs",
            "a/src/net/http.rs",
            "a/src/old/mod.rs",
            "a/src/old/part.rs",
            "a/tests/common/mod.rs",
            "a/tests/e2e.rs",
            "b/src/main.rs",
            "b/src/x.rs",
        ];
        for (from, import, expected) in [
            ("a/src/lib.rs", "mod net", "a/src/net.rs"),
            ("a/src/lib.rs", "mod old", "a/src/old/mod.rs"),
            ("a/src/net.rs", "mod http", "a/src/net/http.rs"),
            ("a/src/old/mod.rs", "mod part", "a/src/old/part.rs"),
            ("a/tests/e2e.rs", "mod common", "a/tests/common/mod.rs"),
            ("a/src/net.rs", "crate::net::http::Get", "a/src/net/http.rs"),
            ("a/src/net.rs", "crate::Error", "a/src/lib.rs"),
            ("b/src/x.rs", "crate::Error", "b/src/main.rs"),
            ("a/src/net.rs", "self::http::Get", "a/src/net/http.rs"),
            ("a/src/net.rs", "http::Get", "a/src/net/http.rs"),
            ("a/src/net/http.rs", "super::Client", "a/src/net.rs"),
            ("a/src/old/part.rs", "super::Client", "a/src/old/mod.rs"),
            ("a/src/net/http.rs", "super::super::Error", "a/src/lib.rs"),
            (
                "a/src/net/http.rs",
                "super::super::old::part::P",
                "a/src/old/part.rs",
            ),
            ("a/src/lib.rs", "super::x", "-"),
            ("b/src/main.rs", "a::net::Client", "a/src/net.rs"),
            ("b/src/main.rs", "a::Client", "a/src/lib.rs"),
            ("a/tests/e2e.rs", "a::net", "a/src/net.rs"),
            ("a/src/bin/tool.rs", "a::Client", "a/src/lib.rs"),
            ("a/src/lib.rs", "b_c::x::Y", "b/src/x.rs"),
            ("a/src/lib.rs", "std::fs", "-"),
        ] {
            let found = resolve(&packages, &files, from, &rust(import));
            assert_eq!(found, expected, "{import} in {from}");
        }
    }

    #[test]
    fn typescript_rules() {
        let config = serde_json::from_str(
            r#"{ "compilerOptions": { "baseUrl": "./src", "paths": {
                "@/*": ["*"], "@/special/*": ["../other/*"], "config": ["app/config.ts"]
            } } }"#,
        )
        .unwrap();
        let packages = Packages {
            npm: HashMap::from([
                ("@shop/ui".into(), "packages/ui".into()),
                ("tools".into(), "packages/tools".into()),
            ]),
            ts_paths: HashMap::from([("web".into(), aliases(Path::new("web"), config))]),
            ..Packages::default()
        };
        let files = [
            "packages/tools/index.ts",
            "packages/ui/button.tsx",
            "packages/ui/src/index.ts",
            "web/other/a.ts",
            "web/src/app/config.ts",
            "web/src/app/index.tsx",
            "web/src/app/user.service.ts",
        ];
        for (from, text, expected) in [
            ("web/src/main.ts", "./app", "web/src/app/index.tsx"),
            ("web/src/main.ts", "./app/config", "web/src/app/config.ts"),
            (
                "web/src/main.ts",
                "./app/config.js",
                "web/src/app/config.ts",
            ),
            (
                "web/src/main.ts",
                "./app/config.ts",
                "web/src/app/config.ts",
            ),
            (
                "web/src/main.ts",
                "./app/user.service",
                "web/src/app/user.service.ts",
            ),
            ("web/src/app/user.service.ts", ".", "web/src/app/index.tsx"),
            (
                "web/src/app/user.service.ts",
                "../app/config",
                "web/src/app/config.ts",
            ),
            ("web/src/main.ts", "@/app/config", "web/src/app/config.ts"),
            ("web/src/main.ts", "@/special/a", "web/other/a.ts"),
            ("web/src/main.ts", "config", "web/src/app/config.ts"),
            ("web/src/main.ts", "app/config", "web/src/app/config.ts"),
            ("web/src/main.ts", "@shop/ui", "packages/ui/src/index.ts"),
            (
                "web/src/main.ts",
                "@shop/ui/button",
                "packages/ui/button.tsx",
            ),
            ("web/src/main.ts", "tools", "packages/tools/index.ts"),
            ("packages/tools/index.ts", "@/app/config", "-"),
            ("web/src/main.ts", "../../../outside", "-"),
            ("web/src/main.ts", "react", "-"),
        ] {
            let found = resolve(&packages, &files, from, &RawImport::Specifier(text.into()));
            assert_eq!(found, expected, "{text} in {from}");
        }
    }
}
