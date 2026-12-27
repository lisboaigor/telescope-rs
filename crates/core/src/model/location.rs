//! A point in a file.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Point in a file, in the project's single convention.
///
/// Line and column start at **1**, and the column counts **UTF-8 bytes**. LSP
/// counts from 0 and, by default, in UTF-16: the conversion happens at the edge
/// (`lsp`, and the `editor` crate for VS Code), never here.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Location {
    /// Absolute path.
    pub path: PathBuf,
    /// Line, starting at 1.
    pub line: u32,
    /// Column in bytes, starting at 1.
    pub column: u32,
}
