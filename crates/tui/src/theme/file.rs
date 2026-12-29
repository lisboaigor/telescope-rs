//! Themes as files: the ones that come with the program and the ones of the user, in
//! `themes/<name>.toml` inside of the settings folder. The format is in
//! `docs/integrations.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ratatui::style::Color;
use toml::{Table, Value};

use super::{DEFAULT, NEON, Theme};

/// The names, and the text of the file of each one.
macro_rules! themes {
    ($($name:literal,)*) => {
        &[$(($name, include_str!(concat!("../../themes/", $name, ".toml"))),)*]
    };
}

/// The ones that come with the program, by name. The default has no file: it is [`NEON`].
const BUILT_IN: &[(&str, &str)] = themes![
    "acid",
    "acme",
    "adwaita-dark",
    "adwaita-light",
    "akari-dawn",
    "akari-night",
    "amberwood",
    "andromeda",
    "ao",
    "ashen",
    "ashokai",
    "ashokai-brahn",
    "ashokai-evermoor",
    "ashokai-urple",
    "ataraxia",
    "atlas-ragnarok",
    "aura-dark",
    "aura-dark-soft",
    "aurara",
    "autumn",
    "autumn-night",
    "ayu-dark",
    "ayu-evolve",
    "ayu-light",
    "ayu-mirage",
    "base16-default",
    "base16-default-dark",
    "base16-default-light",
    "base16-terminal",
    "base16-transparent",
    "beans",
    "bogster",
    "bogster-light",
    "boo-berry",
    "carbon",
    "carbonfox",
    "catppuccin-frappe",
    "catppuccin-latte",
    "catppuccin-macchiato",
    "catppuccin-mocha",
    "curzon",
    "cyan-light",
    "darcula",
    "darcula-solid",
    "dark-high-contrast",
    "dark-plus",
    "dark-synthwave",
    "doom-acario-dark",
    "doom-one",
    "dracula",
    "dracula-at-night",
    "earl-grey",
    "eiffel",
    "eldritch",
    "eldritch-transparent",
    "emacs",
    "everblush",
    "everforest-dark",
    "everforest-light",
    "faded-prism",
    "ferra",
    "flatwhite",
    "fleet-dark",
    "flexoki-dark",
    "flexoki-light",
    "flynt-dark",
    "flynt-light",
    "focus-nova",
    "github-dark",
    "github-dark-colorblind",
    "github-dark-dimmed",
    "github-dark-high-contrast",
    "github-dark-tritanopia",
    "github-light",
    "github-light-colorblind",
    "github-light-high-contrast",
    "github-light-tritanopia",
    "gruber-darker",
    "gruvbox-dark",
    "gruvbox-dark-hard",
    "gruvbox-dark-soft",
    "gruvbox-light",
    "gruvbox-light-hard",
    "gruvbox-light-soft",
    "gruvbox-material",
    "gruvbox-material-dark-hard",
    "gruvbox-material-dark-medium",
    "gruvbox-material-dark-soft",
    "gruvbox-material-light-hard",
    "gruvbox-material-light-medium",
    "gruvbox-material-light-soft",
    "hazyland",
    "heisenberg",
    "helix",
    "hex-lavender",
    "hex-poison",
    "hex-steel",
    "hex-toxic",
    "horizon-dark",
    "iceberg-dark",
    "iceberg-light",
    "ingrid",
    "iroaseta",
    "jellybeans",
    "jetbrains-cyan-light",
    "jetbrains-dark",
    "kanagawa",
    "kanagawa-dragon",
    "kanagawa-lotus",
    "kaolin-dark",
    "kaolin-light",
    "kaolin-valley-dark",
    "kinda-nvim",
    "kinda-nvim-light",
    "lapis-aquamarine",
    "material-darker",
    "material-deep-ocean",
    "material-oceanic",
    "material-palenight",
    "meliora",
    "mellow",
    "merionette",
    "modus-operandi",
    "modus-operandi-deuteranopia",
    "modus-operandi-tinted",
    "modus-operandi-tritanopia",
    "molokai",
    "monokai",
    "monokai-aqua",
    "monokai-pro",
    "monokai-pro-machine",
    "monokai-pro-octagon",
    "monokai-pro-ristretto",
    "monokai-pro-spectrum",
    "monokai-soda",
    "naysayer",
    "neonotte",
    "neonotte84",
    "new-moon",
    "night-owl",
    "night-rider",
    "nightfox",
    "noctis",
    "noctis-bordo",
    "nord",
    "nord-light",
    "nord-night",
    "nvchad-solarized-dark",
    "nvim-dark",
    "nyxvamp-obsidian",
    "nyxvamp-radiance",
    "nyxvamp-transparent",
    "nyxvamp-veil",
    "ocean-space",
    "omicron-dark",
    "omicron-light",
    "one-dark",
    "onedark-vibrant",
    "onedarker",
    "onedarker-vibrant",
    "onelight",
    "papercolor-dark",
    "papercolor-light",
    "peachpuff",
    "penumbra+",
    "poimandres",
    "poimandres-storm",
    "pop-dark",
    "quiet-light",
    "rasmus",
    "rose-pine",
    "rose-pine-dawn",
    "rose-pine-moon",
    "seoul256-dark",
    "seoul256-dark-hard",
    "seoul256-dark-soft",
    "seoul256-light",
    "seoul256-light-hard",
    "seoul256-light-soft",
    "serika-dark",
    "serika-light",
    "sidra",
    "snazzy",
    "solarized-dark",
    "solarized-light",
    "sonokai",
    "spacebones-light",
    "starlight",
    "sunset",
    "term16-dark",
    "term16-light",
    "tokyonight",
    "tokyonight-day",
    "tokyonight-moon",
    "tokyonight-storm",
    "ttox",
    "ttox-soft",
    "varua",
    "vesper",
    "vesper-transparent",
    "vim-dark-high-contrast",
    "vintage",
    "voxed",
    "wolf-alabaster-dark",
    "wolf-alabaster-dark-bg",
    "wolf-alabaster-dark-mono",
    "wolf-alabaster-light",
    "wolf-alabaster-light-bg",
    "wolf-alabaster-light-mono",
    "yellowed",
    "yo",
    "yo-berry",
    "yo-light",
    "zed-onedark",
    "zed-onelight",
];

/// Text of a theme of the program.
fn built_in(name: &str) -> Option<&'static str> {
    if name == DEFAULT {
        return Some("");
    }
    let place = BUILT_IN
        .binary_search_by_key(&name, |(name, _)| name)
        .ok()?;
    BUILT_IN.get(place).map(|(_, text)| *text)
}

/// Where the user keeps theirs, inside of the settings folder.
pub const FOLDER: &str = "themes";

/// Why a theme cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    /// Neither the program nor the user has it.
    #[error("there is no theme `{0}`")]
    NotFound(String),
    /// The file is there, but cannot be read.
    #[error("the theme `{name}` could not be read: {source}")]
    Unreadable {
        /// Theme.
        name: String,
        /// Failure.
        source: std::io::Error,
    },
    /// The file is not valid TOML.
    #[error("the theme `{name}` is not valid, on line {line}: {message}")]
    Invalid {
        /// Theme.
        name: String,
        /// Line, from 1.
        line: usize,
        /// What is wrong.
        message: String,
    },
    /// A key that is no color of the screen: most likely a typo.
    #[error("the theme `{name}` has an unknown key, `{key}`")]
    UnknownKey {
        /// Theme.
        name: String,
        /// Key.
        key: String,
    },
    /// Neither `#rrggbb` nor a name of the palette.
    #[error("the theme `{name}` has no valid color in `{key}`")]
    NotAColor {
        /// Theme.
        name: String,
        /// Key.
        key: String,
    },
    /// It inherits from itself, directly or through others.
    #[error("the theme `{0}` inherits from itself")]
    Loop(String),
}

/// A theme that can be chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Name.
    pub name: String,
    /// It is a file of the user, and not one that comes with the program.
    pub is_own: bool,
    /// The colors, or why the file cannot be used.
    pub theme: Result<Theme, String>,
}

/// All the themes, by name. `folder` is that of the user.
#[must_use]
pub fn list(folder: Option<&Path>) -> Vec<Entry> {
    let own: BTreeSet<String> = folder
        .and_then(|folder| std::fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let is_theme = path
                .extension()
                .is_some_and(|extension| extension == "toml");
            let name = path.file_stem()?.to_str()?;
            is_theme.then(|| name.to_owned())
        })
        .collect();
    let built_in = BUILT_IN.iter().map(|(name, _)| *name);
    let built_in = built_in.chain([DEFAULT]).map(str::to_owned);
    let names: BTreeSet<String> = built_in.chain(own.iter().cloned()).collect();
    names
        .into_iter()
        .map(|name| Entry {
            is_own: own.contains(&name),
            theme: load(folder, &name).map_err(|error| error.to_string()),
            name,
        })
        .collect()
}

/// Reads a theme and those it inherits from. A file of the user comes before the theme of the
/// program with the same name, and may inherit from it.
///
/// # Errors
///
/// See [`ThemeError`].
pub fn load(folder: Option<&Path>, name: &str) -> Result<Theme, ThemeError> {
    // The first one to say something wins: it is the closest to what was asked for.
    let mut palette: BTreeMap<String, Color> = BTreeMap::new();
    let mut colors: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut read = Vec::new();
    let mut next = Some(name.to_owned());
    while let Some(name) = next.take() {
        let table = parse(&name, &find(folder, &name, &mut read)?)?;
        for (key, value) in table {
            let invalid = || ThemeError::NotAColor {
                name: name.clone(),
                key: key.clone(),
            };
            match (key.as_str(), value) {
                ("inherits", Value::String(parent)) => next = Some(parent),
                ("palette", Value::Table(own)) => {
                    for (key, value) in own {
                        let color = value.as_str().and_then(hex);
                        let color = color.ok_or_else(|| ThemeError::NotAColor {
                            name: name.clone(),
                            key: format!("palette.{key}"),
                        })?;
                        palette.entry(key).or_insert(color);
                    }
                }
                (_, Value::String(value)) => {
                    colors.entry(key).or_insert((value, name.clone()));
                }
                _ => return Err(invalid()),
            }
        }
    }

    let mut theme = NEON;
    let mut set = |key: &str, value: &str, name: &str| {
        let place = place(&mut theme, key).ok_or_else(|| ThemeError::UnknownKey {
            name: name.to_owned(),
            key: key.to_owned(),
        })?;
        let color = hex(value).or_else(|| palette.get(value).copied());
        *place = color.ok_or_else(|| ThemeError::NotAColor {
            name: name.to_owned(),
            key: key.to_owned(),
        })?;
        Ok(())
    };
    for (key, like) in LIKE {
        if let (None, Some((value, name))) = (colors.get(key), colors.get(like)) {
            set(key, value, name)?;
        }
    }
    for (key, (value, name)) in &colors {
        set(key, value, name)?;
    }
    Ok(theme)
}

/// Colors that, when the theme does not say, are the same as others.
const LIKE: [(&str, &str); 7] = [
    ("horizon", "background"),
    ("keyword", "incoming"),
    ("comment", "dim"),
    ("string", "ok"),
    ("literal", "cycle"),
    ("type", "outgoing"),
    ("function", "focus"),
];

/// Where the color of a key goes.
fn place<'a>(theme: &'a mut Theme, key: &str) -> Option<&'a mut Color> {
    Some(match key {
        "text" => &mut theme.text,
        "dim" => &mut theme.dim,
        "soft" => &mut theme.soft,
        "faint" => &mut theme.faint,
        "focus" => &mut theme.focus,
        "outgoing" => &mut theme.outgoing,
        "incoming" => &mut theme.incoming,
        "cycle" => &mut theme.cycle,
        "ok" => &mut theme.ok,
        "background" => &mut theme.background,
        "horizon" => &mut theme.horizon,
        "grid" => &mut theme.grid,
        "veil" => &mut theme.veil,
        "card" => &mut theme.card,
        "card-focus" => &mut theme.card_focus,
        "window" => &mut theme.window,
        "hottest" => &mut theme.hottest,
        "keyword" => &mut theme.keyword,
        "comment" => &mut theme.comment,
        "string" => &mut theme.string,
        "literal" => &mut theme.literal,
        "type" => &mut theme.type_name,
        "function" => &mut theme.function,
        _ => return None,
    })
}

/// `#rrggbb`.
fn hex(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    let is_hex = digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    let number = u32::from_str_radix(digits, 16).ok().filter(|_| is_hex)?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some(Color::Rgb(red, green, blue))
}

/// Text of the first theme with this name that was not read yet.
fn find(
    folder: Option<&Path>,
    name: &str,
    read: &mut Vec<(String, bool)>,
) -> Result<String, ThemeError> {
    // A name, and not a way out of the folder.
    let own = folder
        .filter(|_| !name.contains(['/', '\\']))
        .map(|folder| PathBuf::from(folder).join(format!("{name}.toml")));
    let is_new = |is_own| !read.contains(&(name.to_owned(), is_own));
    if let Some(path) = own.filter(|_| is_new(true)) {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                read.push((name.to_owned(), true));
                return Ok(text);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(source) => {
                return Err(ThemeError::Unreadable {
                    name: name.to_owned(),
                    source,
                });
            }
        }
    }
    match built_in(name).filter(|_| is_new(false)) {
        Some(text) => {
            read.push((name.to_owned(), false));
            Ok(text.to_owned())
        }
        None if read.iter().any(|(other, _)| other == name) => {
            Err(ThemeError::Loop(name.to_owned()))
        }
        None => Err(ThemeError::NotFound(name.to_owned())),
    }
}

fn parse(name: &str, text: &str) -> Result<Table, ThemeError> {
    text.parse().map_err(|error: toml::de::Error| {
        let start = error.span().map_or(0, |span| span.start);
        let above = text.get(..start).unwrap_or_default();
        ThemeError::Invalid {
            name: name.to_owned(),
            line: above.matches('\n').count() + 1,
            message: error.message().to_owned(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contrast of WCAG, from 1 to 21.
    fn contrast(one: Color, other: Color) -> f64 {
        let light = |color| {
            let Color::Rgb(red, green, blue) = color else {
                panic!("{color:?}");
            };
            let [red, green, blue] = [red, green, blue].map(|part| {
                let part = f64::from(part) / 255.0;
                if part <= 0.04045 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05
        };
        let (one, other) = (light(one), light(other));
        one.max(other) / one.min(other)
    }

    #[test]
    fn the_themes_of_the_program_can_be_read() {
        for name in BUILT_IN.iter().map(|(name, _)| *name).chain([DEFAULT]) {
            let theme = load(None, name).unwrap();
            let surfaces = [theme.background, theme.horizon, theme.window, theme.card];
            let inks = [
                ("text", theme.text, 4.5),
                ("soft", theme.soft, 4.0),
                ("dim", theme.dim, 2.5),
                ("comment", theme.comment, 2.5),
                ("focus", theme.focus, 2.5),
                ("outgoing", theme.outgoing, 2.5),
                ("incoming", theme.incoming, 2.5),
                ("cycle", theme.cycle, 2.5),
                ("ok", theme.ok, 2.5),
                ("hottest", theme.hottest, 2.5),
                ("keyword", theme.keyword, 2.5),
                ("string", theme.string, 2.5),
                ("literal", theme.literal, 2.5),
                ("type", theme.type_name, 2.5),
                ("function", theme.function, 2.5),
            ];
            for (key, ink, least) in inks {
                for surface in surfaces {
                    let found = contrast(ink, surface);
                    assert!(found >= least, "{name}: {key} {found:.2} on {surface:?}");
                }
            }
            for ink in [theme.text, theme.focus] {
                let found = contrast(ink, theme.card_focus);
                assert!(found >= 2.5, "{name}: {ink:?} {found:.2} on the focus");
            }
        }
    }

    #[test]
    fn every_file_is_in_the_list() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/themes");
        let files = std::fs::read_dir(folder).unwrap();
        let names: BTreeSet<String> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter_map(|name| Some(name.strip_suffix(".toml")?.to_owned()))
            .collect();
        // In order too: they are found by binary search.
        assert!(names.iter().eq(BUILT_IN.iter().map(|(name, _)| name)));
    }

    #[test]
    fn colors_are_written_in_one_way() {
        assert_eq!(hex("#0aF010"), Some(Color::Rgb(0x0a, 0xf0, 0x10)));
        for wrong in ["0aF010", "#fff", "#+12345", "#ação", ""] {
            assert_eq!(hex(wrong), None, "{wrong}");
        }
    }
}
