//! Understands the structure of a software project: modules, folders, files,
//! imports and symbols.
//!
//! This crate **knows no UI**. It returns data (all of it serializable) and the
//! UI decides how to show it. The entry point is [`explorer::Explorer`].
//!
//! Flow: [`scan`] reads the disk, [`imports`] links the files, [`layers`] orders
//! the modules, and the result is an immutable [`model::Project`]. [`query`]
//! answers questions about it. [`lsp`] fetches symbols on demand, and [`git`] who changed
//! what.

pub mod explorer;
pub mod git;
pub mod imports;
pub mod languages;
pub mod layers;
pub mod lsp;
mod manifest;
pub mod model;
pub mod paths;
pub mod program;
pub mod query;
pub mod review;
pub mod rules;
pub mod scan;
pub mod source;
pub mod symbols;
mod syntax;
pub mod trend;
