//! How the server of a language is doing.

use serde::{Deserialize, Serialize};

/// State of an LSP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LspStatus {
    /// Starting.
    Starting,
    /// Reading the project. Relations may still be incomplete.
    Indexing,
    /// Ready.
    Ready,
    /// The answers come from the server of the editor, and none was started.
    Shared,
    /// It will not work: the reason, to be shown.
    Unavailable(String),
}
