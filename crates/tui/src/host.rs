//! Neovim for the explorer: finding it, and lending its language server to the core.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use telescope_rs_core::lsp::convert::Encoding;
use telescope_rs_core::lsp::host::Host;
use telescope_rs_editor::neovim;

/// Where the Neovim in use is, which may be found, or go away, while the explorer runs.
#[derive(Debug, Clone, Default)]
pub(crate) struct Address(Arc<Mutex<Option<PathBuf>>>);

impl Address {
    pub(crate) fn get(&self) -> Option<PathBuf> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn set(&self, address: Option<PathBuf>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = address;
    }
}

impl Host for Address {
    fn server(&self, file: &Path) -> Option<Encoding> {
        // Neovim not answering is the same as it having no server: ours does the work.
        match neovim::server(&self.get()?, file).ok()??.as_str() {
            "utf-8" => Some(Encoding::Utf8),
            "utf-16" => Some(Encoding::Utf16),
            _ => None,
        }
    }

    fn request(&self, file: &Path, method: &str, params: Value) -> Result<Value, String> {
        let address = self.get().ok_or("Neovim is gone")?;
        neovim::request(&address, file, method, &params).map_err(|error| error.to_string())
    }
}
