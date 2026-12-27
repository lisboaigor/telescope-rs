//! Bridge to the code editor in use.
//!
//! It lives outside the core because understanding the project does not depend on
//! an editor, and outside the TUI because another UI may reuse it.

use std::path::PathBuf;

use telescope_rs_core::model::Location;

pub mod detect;
pub mod neovim;
pub mod vscode;

/// The editor found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Editor {
    /// Running Neovim, by the address of its server.
    Neovim {
        /// Socket (`v:servername`).
        address: PathBuf,
    },
    /// VS Code, through the `code` program.
    VsCode,
}

/// Failure talking to the editor.
#[derive(Debug, thiserror::Error)]
pub enum EditorError {
    /// The program is not installed.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The program answered with an error.
    #[error("{program} failed: {message}")]
    Failed {
        /// Program called.
        program: &'static str,
        /// Error output.
        message: String,
    },
    /// Error running the program.
    #[error("could not talk to the editor")]
    Io(#[from] std::io::Error),
}

/// Opens the point in the editor.
///
/// # Errors
///
/// See [`EditorError`].
pub fn open(editor: &Editor, location: &Location) -> Result<(), EditorError> {
    match editor {
        Editor::Neovim { address } => neovim::open(address, location),
        Editor::VsCode => vscode::open(location),
    }
}

/// Where the cursor is. `None` if the editor cannot tell (VS Code) or if the
/// current file has no name.
///
/// # Errors
///
/// See [`EditorError`].
pub fn cursor(editor: &Editor) -> Result<Option<Location>, EditorError> {
    match editor {
        Editor::Neovim { address } => neovim::cursor(address),
        Editor::VsCode => Ok(None),
    }
}
