//! What is inside a file, according to the LSP server.

use serde::{Deserialize, Serialize};

use super::{FileId, Location};

/// Symbols of a file, in pre-order: each parent comes right before its children.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outline {
    /// File described.
    pub file: FileId,
    /// Symbols. [`SymbolRef::index`] points here.
    pub symbols: Vec<Symbol>,
}

/// A declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    /// Name, without parentheses or type.
    pub name: String,
    /// Classification.
    pub kind: SymbolKind,
    /// Position of the parent in `Outline::symbols`; `None` at the top of the file.
    pub parent: Option<usize>,
    /// Where the **name** is (LSP `selectionRange`).
    pub location: Location,
}

/// Classification, reduced to what helps to read the structure. The words the UI
/// shows ("field", "method") are the UI's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SymbolKind {
    /// `mod`, `namespace`.
    Module,
    /// `struct`.
    Struct,
    /// `class`.
    Class,
    /// `enum`.
    Enum,
    /// `enum` variant.
    Variant,
    /// `trait` or `interface`.
    Interface,
    /// Rust `impl` block, which rust-analyzer returns as `Object`.
    Impl,
    /// Type alias.
    TypeAlias,
    /// Free function.
    Function,
    /// Method or constructor.
    Method,
    /// Field or property.
    Field,
    /// Constant or top-level variable.
    Constant,
    /// Everything else. Shown, but without emphasis.
    Other,
}

/// A symbol of an [`Outline`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SymbolRef {
    /// File.
    pub file: FileId,
    /// Position in `Outline::symbols`.
    pub index: usize,
}

/// Links of a symbol. Their meaning depends on its kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Relations {
    /// Function or method.
    Calls {
        /// Who calls it.
        callers: Vec<SymbolTarget>,
        /// What it calls.
        callees: Vec<SymbolTarget>,
    },
    /// Trait or interface.
    Implementations(Vec<SymbolTarget>),
    /// Everything else: where it is used.
    References(Vec<SymbolTarget>),
    /// Lines with its name, found without a server. They may be about something else with the
    /// same name.
    Mentions(Vec<SymbolTarget>),
}

/// The other side of a link. May be outside the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolTarget {
    /// Name of the function or method, for calls. For the others, the line of code it
    /// is on.
    pub label: String,
    /// File in the project; `None` if it belongs to a dependency.
    pub file: Option<FileId>,
    /// Where it is.
    pub location: Location,
}
