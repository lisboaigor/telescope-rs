//! The settings folder of the user, with the only files the program writes: nothing goes to the
//! explored project.

use std::io;
use std::path::{Path, PathBuf};

use toml::Table;

/// `$XDG_CONFIG_HOME/tscope`, or inside `~/.config`; on Windows, inside `%APPDATA%`. Who has the
/// folder of the old name, `telescope-rs`, and not this one, goes on with it.
#[must_use]
pub fn folder() -> Option<PathBuf> {
    base("XDG_CONFIG_HOME", ".config", "APPDATA")
}

/// `$XDG_CACHE_HOME/tscope`, or inside `~/.cache`, on Windows inside `%LOCALAPPDATA%`: what
/// can be made again, as the copies for the pull requests.
#[must_use]
pub fn cache() -> Option<PathBuf> {
    base("XDG_CACHE_HOME", ".cache", "LOCALAPPDATA")
}

/// The folder of the program: in `asked` if the user says so, or in the usual place of the system.
fn base(asked: &str, in_home: &str, on_windows: &str) -> Option<PathBuf> {
    let absolute = |name: &str| {
        let path = PathBuf::from(std::env::var_os(name)?);
        path.is_absolute().then_some(path)
    };
    let usual = || {
        if cfg!(windows) {
            absolute(on_windows)
        } else {
            Some(absolute("HOME")?.join(in_home))
        }
    };
    Some(of_the_program(&absolute(asked).or_else(usual)?))
}

/// The folder inside of `base`: `tscope`, or the one of the old name if only that one is there.
fn of_the_program(base: &Path) -> PathBuf {
    let new = base.join("tscope");
    let old = base.join("telescope-rs");
    if !new.exists() && old.exists() {
        old
    } else {
        new
    }
}

/// Folder of the languages that the user added.
#[must_use]
pub fn languages() -> Option<PathBuf> {
    Some(folder()?.join("languages"))
}

/// `file` itself or, if it is not there, the one that came with the program: so
/// `languages/csharp.toml` works from any folder.
#[must_use]
pub fn shipped(file: &Path) -> PathBuf {
    // It may be a link in a folder of the `PATH`.
    let program = std::env::current_exe()
        .and_then(|program| tscope_core::paths::canonical(&program))
        .ok();
    let beside = program.as_deref().and_then(Path::parent);
    beside
        .and_then(|beside| shipped_in(beside, file))
        .unwrap_or_else(|| file.to_path_buf())
}

/// Where `file` came with the program that is in `beside`, if it is not on the disk as asked.
fn shipped_in(beside: &Path, file: &Path) -> Option<PathBuf> {
    if file.is_absolute() || file.exists() {
        return None;
    }
    // Beside it in the packages and in the installer of Windows, in `share` on Linux.
    [beside.join(file), beside.join("../share/tscope").join(file)]
        .into_iter()
        .find(|path| path.is_file())
}

/// Name of the file with what the user chose, inside of [`folder`].
pub const FILE: &str = "config.toml";

/// Why the settings cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The file cannot be read or written.
    #[error("{0}")]
    Io(#[from] io::Error),
    /// The file is not valid TOML.
    #[error("{FILE} is not valid: {0}")]
    Invalid(String),
    /// The theme is not a text.
    #[error("in {FILE}, `theme` must be a name between quotes")]
    NotAName,
    /// The format is not a yes or a no.
    #[error("in {FILE}, `graph` must be true or false")]
    NotABool,
}

/// Name of the theme the user chose. `None` without the file, or if it does not say.
///
/// # Errors
///
/// If the file exists and cannot be understood.
pub fn theme(file: &Path) -> Result<Option<String>, SettingsError> {
    match parse(&read(file)?)?.get("theme") {
        None => Ok(None),
        Some(name) => {
            let name = name.as_str().ok_or(SettingsError::NotAName)?;
            Ok(Some(name.to_owned()))
        }
    }
}

/// Whether the levels are drawn as a graph: `true`, unless the user chose the rows.
///
/// # Errors
///
/// If the file exists and cannot be understood.
pub fn graph(file: &Path) -> Result<bool, SettingsError> {
    match parse(&read(file)?)?.get("graph") {
        None => Ok(true),
        Some(value) => value.as_bool().ok_or(SettingsError::NotABool),
    }
}

/// Keeps the name of the theme. Everything else in the file stays as the user wrote it.
///
/// # Errors
///
/// If the file cannot be read, understood or written. One that cannot be understood is not
/// overwritten.
pub fn save_theme(file: &Path, name: &str) -> Result<(), SettingsError> {
    save(file, "theme", name.into(), SettingsError::NotAName)
}

/// Keeps the format of the levels, as [`save_theme`] does with the theme.
///
/// # Errors
///
/// As those of [`save_theme`].
pub fn save_graph(file: &Path, graph: bool) -> Result<(), SettingsError> {
    save(file, "graph", graph.into(), SettingsError::NotABool)
}

/// Writes the line of `key`, in its place or before everything.
fn save(
    file: &Path,
    key: &str,
    value: toml::Value,
    unwritten: SettingsError,
) -> Result<(), SettingsError> {
    let old = read(file)?;
    parse(&old)?;
    let line = format!("{key} = {value}");
    let is_own = |text: &str| {
        let after = text.trim_start().strip_prefix(key);
        after.is_some_and(|after| after.trim_start().starts_with('='))
    };
    let mut lines: Vec<&str> = old.lines().collect();
    // After the first table, the key would be of the table.
    let mut own = lines
        .iter()
        .take_while(|text| !text.trim_start().starts_with('['));
    match own.position(|text| is_own(text)) {
        Some(place) => lines[place] = &line,
        None => lines.insert(0, &line),
    }
    let new = lines.join("\n") + "\n";
    // The file may be written in a way that the lines above do not expect.
    if parse(&new)?.get(key) != Some(&value) {
        return Err(unwritten);
    }
    Ok(replace(file, new.as_bytes())?)
}

/// Writes a whole file, creating its folder. It is written aside and renamed: an interruption
/// leaves the old one whole.
///
/// # Errors
///
/// If it cannot be written.
pub fn replace(file: &Path, content: &[u8]) -> io::Result<()> {
    // A link, as those of who keeps the settings in a repository, stays a link.
    let file = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut draft = file.clone().into_os_string();
    draft.push(format!(".{}", std::process::id()));
    std::fs::write(&draft, content)?;
    std::fs::rename(draft, file)
}

/// Text of the file. Without the file, nothing.
fn read(file: &Path) -> io::Result<String> {
    match std::fs::read_to_string(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        read => read,
    }
}

fn parse(text: &str) -> Result<Table, SettingsError> {
    let table = text.parse();
    table.map_err(|error: toml::de::Error| SettingsError::Invalid(error.message().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_the_old_name_is_kept_until_there_is_a_new_one() {
        let base = std::env::temp_dir().join(format!("tscope-settings-{}", std::process::id()));
        let at = |name: &str| base.join(name);
        assert_eq!(of_the_program(&base), at("tscope"));
        std::fs::create_dir_all(at("telescope-rs")).unwrap();
        assert_eq!(of_the_program(&base), at("telescope-rs"));
        std::fs::create_dir_all(at("tscope")).unwrap();
        assert_eq!(of_the_program(&base), at("tscope"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_language_that_came_with_the_program_is_found_from_any_folder() {
        let base = std::env::temp_dir().join(format!("tscope-shipped-{}", std::process::id()));
        let file = Path::new("languages/of-the-test.toml");
        let (beside, bin) = (base.join("app"), base.join("usr/bin"));
        let share = base.join("usr/share/tscope");
        std::fs::create_dir_all(&bin).unwrap();
        for folder in [&beside, &share] {
            std::fs::create_dir_all(folder.join("languages")).unwrap();
            std::fs::write(folder.join(file), "").unwrap();
        }

        assert_eq!(shipped_in(&beside, file), Some(beside.join(file)));
        let found = shipped_in(&bin, file).unwrap();
        assert_eq!(
            found.canonicalize().unwrap(),
            share.join(file).canonicalize().unwrap()
        );
        // What is on the disk as asked comes first, and a missing one stays missing.
        assert_eq!(shipped_in(&beside, Path::new("Cargo.toml")), None);
        assert_eq!(shipped_in(&beside, &beside.join("missing.toml")), None);
        assert_eq!(shipped_in(&beside, Path::new("missing.toml")), None);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
