//! Which themes belong together, by their names: the variants of one package are chosen in a
//! group of their own.

/// The beginnings of names that several themes share, and the group of each one. A theme belongs
/// to it if its name is the beginning, or goes on with a `-`.
const FAMILIES: &[(&str, &str)] = &[
    ("adwaita", "adwaita"),
    ("akari", "akari"),
    ("ashokai", "ashokai"),
    ("aura", "aura"),
    ("autumn", "autumn"),
    ("ayu", "ayu"),
    ("base16", "base16"),
    ("bogster", "bogster"),
    ("catppuccin", "catppuccin"),
    ("darcula", "darcula"),
    ("doom", "doom"),
    ("dracula", "dracula"),
    ("eldritch", "eldritch"),
    ("everforest", "everforest"),
    ("flexoki", "flexoki"),
    ("flynt", "flynt"),
    ("github", "github"),
    ("gruvbox", "gruvbox"),
    ("gruvbox-material", "gruvbox-material"),
    ("hex", "hex"),
    ("iceberg", "iceberg"),
    ("jetbrains", "jetbrains"),
    ("kanagawa", "kanagawa"),
    ("kaolin", "kaolin"),
    ("kinda-nvim", "kinda-nvim"),
    ("material", "material"),
    ("modus", "modus"),
    ("monokai", "monokai"),
    ("neonotte", "neonotte"),
    ("neonotte84", "neonotte"),
    ("noctis", "noctis"),
    ("nord", "nord"),
    ("nyxvamp", "nyxvamp"),
    ("omicron", "omicron"),
    ("one-dark", "one"),
    ("onedark", "one"),
    ("onedarker", "one"),
    ("onelight", "one"),
    ("papercolor", "papercolor"),
    ("poimandres", "poimandres"),
    ("rose-pine", "rose-pine"),
    ("seoul256", "seoul256"),
    ("serika", "serika"),
    ("solarized", "solarized"),
    ("term16", "term16"),
    ("tokyonight", "tokyonight"),
    ("ttox", "ttox"),
    ("vesper", "vesper"),
    ("wolf-alabaster", "wolf-alabaster"),
    ("yo", "yo"),
    ("zed", "zed"),
];

/// The group of the theme called `name`: its own name, if no other can share it.
#[must_use]
pub fn of(name: &str) -> &str {
    let shares = |beginning: &str| {
        let rest = name.strip_prefix(beginning);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    };
    let found = FAMILIES.iter().filter(|(beginning, _)| shares(beginning));
    // The longest says the most: `gruvbox-material` is not `gruvbox`.
    let longest = found.max_by_key(|(beginning, _)| beginning.len());
    longest.map_or(name, |(_, family)| family)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_is_a_whole_word_of_the_name() {
        for (name, family) in [
            ("gruvbox-dark-hard", "gruvbox"),
            ("gruvbox-material-light-soft", "gruvbox-material"),
            ("onedarker-vibrant", "one"),
            ("yo", "yo"),
            ("yellowed", "yellowed"),
            ("nordic", "nordic"),
            ("night-owl", "night-owl"),
        ] {
            assert_eq!(of(name), family);
        }
    }
}
