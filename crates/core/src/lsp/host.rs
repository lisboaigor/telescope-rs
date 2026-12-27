//! A language server that someone else already runs, such as the one of an editor.
//!
//! The core does not know who it is: the program that opens the explorer says, with
//! [`crate::explorer::Explorer::open_with`].

use std::fmt::Debug;
use std::path::Path;

use serde_json::Value;

use super::convert::Encoding;

/// Whoever runs servers for the project.
pub trait Host: Debug + Send {
    /// How the server for this file counts columns. `None` if there is none for it.
    fn server(&self, file: &Path) -> Option<Encoding>;

    /// Asks it, and waits.
    ///
    /// # Errors
    ///
    /// What the server or the host says.
    fn request(&self, file: &Path, method: &str, params: Value) -> Result<Value, String>;
}
