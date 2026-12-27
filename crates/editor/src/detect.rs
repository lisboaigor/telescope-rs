//! Finds out which editor is in use.

use std::path::PathBuf;

use crate::Editor;

/// Decides from the environment. `var` reads a variable; receiving it makes the
/// rule testable.
///
/// 1. `NVIM`: set by Neovim in its embedded terminal.
/// 2. `NVIM_LISTEN_ADDRESS`: set by the user.
/// 3. `TERM_PROGRAM=vscode`: VS Code's embedded terminal.
#[must_use]
pub fn detect(var: impl Fn(&str) -> Option<String>) -> Option<Editor> {
    let address = ["NVIM", "NVIM_LISTEN_ADDRESS"]
        .into_iter()
        .find_map(|name| var(name).filter(|value| !value.is_empty()));
    if let Some(address) = address {
        let address = PathBuf::from(address);
        return Some(Editor::Neovim { address });
    }
    (var("TERM_PROGRAM")? == "vscode").then_some(Editor::VsCode)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(variables: &[(&str, &str)]) -> Option<Editor> {
        detect(|name| {
            let found = variables.iter().find(|(own, _)| *own == name);
            found.map(|(_, value)| (*value).to_owned())
        })
    }

    fn neovim(address: &str) -> Option<Editor> {
        let address = PathBuf::from(address);
        Some(Editor::Neovim { address })
    }

    #[test]
    fn neovim_comes_before_the_terminal_it_is_in() {
        let code = ("TERM_PROGRAM", "vscode");
        assert_eq!(with(&[code, ("NVIM", "/a")]), neovim("/a"));
        assert_eq!(with(&[("NVIM_LISTEN_ADDRESS", "/b")]), neovim("/b"));
        assert_eq!(
            with(&[("NVIM_LISTEN_ADDRESS", "/b"), ("NVIM", "/a")]),
            neovim("/a")
        );
        assert_eq!(with(&[code, ("NVIM", "")]), Some(Editor::VsCode));
        assert_eq!(with(&[("TERM_PROGRAM", "iTerm.app")]), None);
        assert_eq!(with(&[]), None);
    }
}
