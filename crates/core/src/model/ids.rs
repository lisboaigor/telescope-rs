//! Ids are positions in the vectors of [`Project`](super::Project). They are only
//! valid inside the `Project` that created them: a new scan generates new ids. To
//! carry something across scans, use the file path.

use serde::{Deserialize, Serialize};

/// Position in `Project::modules`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModuleId(pub u32);

/// Position in `Project::folders`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FolderId(pub u32);

/// Position in `Project::files`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FileId(pub u32);
