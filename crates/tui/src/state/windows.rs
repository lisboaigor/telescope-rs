//! What the user did to the windows. Where each one ends up on the screen is in
//! [`crate::windows`].

use crate::action::Window;
use crate::tiles::{self, Axis, Node, Tile};

/// What the user did to the windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows {
    /// How the screen is divided, with the hidden windows too: they come back to their places.
    pub(crate) tiles: Node,
    /// Shown or hidden with the keys, the last one at the end. The others follow the size of the
    /// terminal.
    pub(crate) toggled: Vec<(Window, bool)>,
    /// The tile the keys act on.
    pub chosen: Option<Tile>,
    /// The line the mouse is moving: the one after this tile, in this axis.
    pub(crate) grabbed: Option<(Tile, Axis)>,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            tiles: tiles::start(),
            toggled: Vec::new(),
            chosen: None,
            grabbed: None,
        }
    }
}

impl Windows {
    /// Whether the keys go to the tiles instead of the screen.
    #[must_use]
    pub const fn is_busy(&self) -> bool {
        self.chosen.is_some()
    }
}
