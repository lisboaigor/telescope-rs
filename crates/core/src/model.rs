//! The data that describes a project. Only data: no access to disk, processes or
//! network.

pub mod commit;
pub mod graph;
pub mod ids;
pub mod language;
pub mod location;
pub mod lsp;
pub mod project;
pub mod review;
pub mod symbol;

pub use commit::Commit;
pub use graph::{Change, Coupling, Diff, ImportGraph, Layering, Link, ModuleLink};
pub use ids::{FileId, FolderId, ModuleId};
pub use language::{
    Blocks, Declares, Description, ImportTarget, Imports, Language, Languages, Manifest, Package,
    Pattern, ReviewRules, Server, Text,
};
pub use location::Location;
pub use lsp::LspStatus;
pub use project::{Folder, Module, Project, SourceFile};
pub use review::{
    ApiChange, ApiKind, Assisted, Comment, Coverage, Duplicate, GivenReview, Level, NewViolation,
    Pull, Review, ReviewState, Risk, Signal, SignalKind, Skip, Step,
};
pub use symbol::{Outline, Relations, Symbol, SymbolKind, SymbolRef, SymbolTarget};
