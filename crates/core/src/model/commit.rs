//! A commit of the repository the project is in.

use serde::{Deserialize, Serialize};

/// A commit, without its changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    /// Full hash.
    pub hash: String,
    /// Name of the author.
    pub author: String,
    /// When it was written, in seconds since 1970.
    pub time: i64,
    /// The assistant that co-wrote it, when its message says so.
    pub assistant: Option<String>,
    /// First line of the message.
    pub subject: String,
}
