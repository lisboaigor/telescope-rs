//! How the screen is divided: a tree whose leaves are the graph and the windows. Every change
//! gives a tree with the same tiles, so nothing is ever over anything else. How large each part
//! is on a screen is in [`crate::windows`].

use crate::action::{Direction, Window};

/// A leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    /// The screen the user is on: a graph, most of the time. It is always there.
    Stage,
    /// A window.
    Window(Window),
}

/// How the parts of a split go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Side by side.
    Row,
    /// One below the other.
    Column,
}

impl Axis {
    /// Axis of a direction, and whether it goes to the end of it.
    #[must_use]
    pub const fn of(direction: Direction) -> (Self, bool) {
        match direction {
            Direction::Left => (Self::Row, false),
            Direction::Right => (Self::Row, true),
            Direction::Up => (Self::Column, false),
            Direction::Down => (Self::Column, true),
        }
    }

    const fn other(self) -> Self {
        match self {
            Self::Row => Self::Column,
            Self::Column => Self::Row,
        }
    }
}

/// A tile, or a division of the room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// Leaf.
    Tile(Tile),
    /// Two or more parts. None of them is a split of the same axis: its parts would be here.
    Split(Axis, Vec<Part>),
}

/// A part of a split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// What it has.
    pub node: Node,
    /// Cells the user moved the line between it and the next part.
    pub shift: i16,
}

impl From<Node> for Part {
    fn from(node: Node) -> Self {
        Self { node, shift: 0 }
    }
}

impl From<Window> for Node {
    fn from(window: Window) -> Self {
        Self::Tile(Tile::Window(window))
    }
}

/// A split of these nodes.
#[must_use]
pub fn split(axis: Axis, nodes: impl IntoIterator<Item = Node>) -> Node {
    Node::Split(axis, nodes.into_iter().map(Part::from).collect())
}

/// The division at the start: the folder, the graph, and the other windows in a column.
#[must_use]
pub fn start() -> Node {
    let right = [Window::Details, Window::Structure, Window::Activity];
    let columns = [
        Window::Folder.into(),
        Node::Tile(Tile::Stage),
        split(Axis::Column, right.map(Node::from)),
    ];
    split(Axis::Row, columns)
}

impl Node {
    /// Whether the tile is somewhere in it.
    #[must_use]
    pub fn has(&self, tile: Tile) -> bool {
        match self {
            Self::Tile(own) => *own == tile,
            Self::Split(_, parts) => parts.iter().any(|part| part.node.has(tile)),
        }
    }

    /// The same without the tiles that are not among `shown`. `None` if nothing is left.
    #[must_use]
    pub fn only(&self, shown: &[Tile]) -> Option<Self> {
        match self {
            Self::Tile(tile) => shown.contains(tile).then_some(Self::Tile(*tile)),
            Self::Split(axis, parts) => {
                let parts = parts.iter().filter_map(|part| {
                    Some(Part {
                        node: part.node.only(shown)?,
                        shift: part.shift,
                    })
                });
                tidy(Self::Split(*axis, parts.collect()))
            }
        }
    }

    /// Which part to enter at each split to get to the tile.
    fn path(&self, tile: Tile) -> Option<Vec<usize>> {
        match self {
            Self::Tile(own) => (*own == tile).then(Vec::new),
            Self::Split(_, parts) => parts.iter().enumerate().find_map(|(index, part)| {
                let mut path = part.node.path(tile)?;
                path.insert(0, index);
                Some(path)
            }),
        }
    }

    /// The split at the end of a path.
    fn split_at(&mut self, path: &[usize]) -> Option<(Axis, &mut Vec<Part>)> {
        let Self::Split(axis, parts) = self else {
            return None;
        };
        match path {
            [] => Some((*axis, parts)),
            [first, rest @ ..] => parts.get_mut(*first)?.node.split_at(rest),
        }
    }
}

/// Closest part after or before `own` that has something on the screen.
fn beside(parts: &[Part], own: usize, forward: bool, shown: &[Tile]) -> Option<usize> {
    let is_shown = |&index: &usize| parts[index].node.only(shown).is_some();
    if forward {
        (own + 1..parts.len()).find(is_shown)
    } else {
        (0..own).rev().find(is_shown)
    }
}

/// Without empty splits, splits of one part, or splits inside of others of the same axis.
fn tidy(node: Node) -> Option<Node> {
    let Node::Split(axis, parts) = node else {
        return Some(node);
    };
    let mut tidied: Vec<Part> = Vec::with_capacity(parts.len());
    for part in parts {
        match tidy(part.node) {
            None => {}
            Some(Node::Split(inner, mut parts)) if inner == axis => {
                // The line after the last one is the one after the whole.
                if let Some(last) = parts.last_mut() {
                    last.shift = part.shift;
                }
                tidied.append(&mut parts);
            }
            Some(node) => tidied.push(Part { node, ..part }),
        }
    }
    match tidied.len() {
        0 | 1 => tidied.pop().map(|part| part.node),
        _ => Some(Node::Split(axis, tidied)),
    }
}

/// Pushes a tile one step: over the next one of its split, or out of the split. A window pushed
/// to the side of another goes below it, and pushed again, past it. At the edge of a part of the
/// screen it takes the whole side.
#[must_use]
pub fn push(root: &Node, tile: Tile, direction: Direction, shown: &[Tile]) -> Node {
    pushed(root, tile, direction, shown).unwrap_or_else(|| root.clone())
}

/// `None` if there is nowhere to go.
fn pushed(root: &Node, tile: Tile, direction: Direction, shown: &[Tile]) -> Option<Node> {
    let (axis, forward) = Axis::of(direction);
    let mut root = root.clone();
    let path = root.path(tile)?;
    let (&own, above) = path.split_last()?;
    let nothing = || Node::Split(axis, Vec::new());

    let (own_axis, parts) = root.split_at(above)?;
    let next = beside(parts, own, forward, shown).filter(|_| own_axis == axis);
    if let Some(next) = next {
        let is_window = tile != Tile::Stage;
        match &mut parts[next].node {
            Node::Split(_, inner) if is_window && !inner.iter().any(has_stage) => {
                inner.push(Node::Tile(tile).into());
                parts[own].node = nothing();
            }
            Node::Tile(Tile::Window(window)) if is_window && axis == Axis::Row => {
                let pair = [Node::from(*window), Node::Tile(tile)];
                parts[next].node = split(Axis::Column, pair);
                parts[own].node = nothing();
            }
            // The graph and what is around it trade places with the tile as a whole.
            _ => {
                let node = std::mem::replace(&mut parts[own].node, nothing());
                parts[own].node = std::mem::replace(&mut parts[next].node, node);
            }
        }
        return tidy(root);
    }

    parts[own].node = nothing();
    let is_root = above.is_empty();
    for depth in (0..above.len()).rev() {
        let (other, parts) = root.split_at(&above[..depth])?;
        if other == axis {
            let place = above[depth] + usize::from(forward);
            parts.insert(place, Node::Tile(tile).into());
            return tidy(root);
        }
    }
    if matches!(root, Node::Split(other, _) if other == axis) && is_root {
        return None;
    }
    let mut nodes = [root, Node::Tile(tile)];
    if !forward {
        nodes.reverse();
    }
    tidy(split(axis, nodes))
}

fn has_stage(part: &Part) -> bool {
    part.node.has(Tile::Stage)
}

/// Puts the tile and the one next to it side by side, if one was below the other, or the other
/// way around. Twice changes nothing.
#[must_use]
pub fn turn(root: &Node, tile: Tile, shown: &[Tile]) -> Node {
    let turned = || {
        let mut root = root.clone();
        let path = root.path(tile)?;
        let (&own, above) = path.split_last()?;
        let (axis, parts) = root.split_at(above)?;
        let next = beside(parts, own, true, shown);
        let next = next.or_else(|| beside(parts, own, false, shown))?;
        let second = parts.remove(own.max(next));
        let first = &mut parts[own.min(next)];
        let node = std::mem::replace(&mut first.node, Node::Tile(tile));
        *first = Part {
            node: split(axis.other(), [node, second.node]),
            shift: second.shift,
        };
        tidy(root)
    };
    turned().unwrap_or_else(|| root.clone())
}

/// Moves the line at the end of the tile, or at its beginning if it is the last one, so that it
/// gets this many cells more. `None` if there is no line in that axis.
#[must_use]
pub fn grow(root: &Node, tile: Tile, axis: Axis, cells: i16, shown: &[Tile]) -> Option<Node> {
    let mut root = root.clone();
    let path = root.path(tile)?;
    for depth in (0..path.len()).rev() {
        let (own_axis, parts) = root.split_at(&path[..depth])?;
        let own = path[depth];
        if own_axis != axis {
            continue;
        }
        let (line, cells) = match beside(parts, own, true, shown) {
            Some(_) => (own, cells),
            None => match beside(parts, own, false, shown) {
                Some(before) => (before, -cells),
                None => continue,
            },
        };
        parts[line].shift = parts[line].shift.saturating_add(cells);
        return Some(root);
    }
    None
}

/// Moves the line right after the tile, on its right or below it, this many cells. Unlike in
/// [`grow`], it is never another line. `None` if there is nothing on that side.
#[must_use]
pub fn slide(root: &Node, tile: Tile, axis: Axis, cells: i16, shown: &[Tile]) -> Option<Node> {
    let mut root = root.clone();
    let path = root.path(tile)?;
    for depth in (0..path.len()).rev() {
        let (own_axis, parts) = root.split_at(&path[..depth])?;
        let own = path[depth];
        if own_axis == axis && beside(parts, own, true, shown).is_some() {
            parts[own].shift = parts[own].shift.saturating_add(cells);
            return Some(root);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Tile; 5] = [
        Tile::Stage,
        Tile::Window(Window::Details),
        Tile::Window(Window::Activity),
        Tile::Window(Window::Folder),
        Tile::Window(Window::Structure),
    ];
    const DETAILS: Tile = ALL[1];

    /// `[…]` side by side, `(…)` one below the other, and the number of each window.
    fn text(node: &Node) -> String {
        match node {
            Node::Tile(Tile::Stage) => "g".into(),
            Node::Tile(Tile::Window(window)) => window.number().to_string(),
            Node::Split(axis, parts) => {
                let inside: Vec<_> = parts.iter().map(|part| text(&part.node)).collect();
                match axis {
                    Axis::Row => format!("[{}]", inside.join(" ")),
                    Axis::Column => format!("({})", inside.join(" ")),
                }
            }
        }
    }

    #[test]
    fn a_push_goes_one_step() {
        use Direction::{Down, Left, Right, Up};
        for (tile, directions, expected) in [
            (DETAILS, &[Down][..], "[3 g (4 1 2)]"),
            (DETAILS, &[Down, Up], "[3 g (1 4 2)]"),
            (DETAILS, &[Left], "[3 g 1 (4 2)]"),
            (DETAILS, &[Left, Left], "[3 1 g (4 2)]"),
            // To the side of a window it goes below it, and then past it.
            (DETAILS, &[Left, Left, Left], "[(3 1) g (4 2)]"),
            (DETAILS, &[Left, Left, Left, Left], "[1 3 g (4 2)]"),
            (DETAILS, &[Left, Left, Left, Left, Left], "[1 3 g (4 2)]"),
            (DETAILS, &[Left, Right], "[3 g (4 2 1)]"),
            // The whole side of the screen.
            (DETAILS, &[Up], "(1 [3 g (4 2)])"),
            (DETAILS, &[Down, Down, Down], "([3 g (4 2)] 1)"),
            (DETAILS, &[Down, Down, Down, Right], "[3 g (4 2) 1]"),
            (Tile::Stage, &[Left], "[g 3 (1 4 2)]"),
            (Tile::Stage, &[Right], "[3 (1 4 2) g]"),
        ] {
            let push = |node: Node, &direction: &Direction| push(&node, tile, direction, &ALL);
            let node = directions.iter().fold(start(), push);
            assert_eq!(text(&node), expected, "{directions:?}");
        }
    }

    #[test]
    fn a_turn_can_be_undone() {
        let turned = turn(&start(), DETAILS, &ALL);
        assert_eq!(text(&turned), "[3 g ([1 4] 2)]");
        assert_eq!(turn(&turned, DETAILS, &ALL), start());
        let graph = turn(&start(), Tile::Stage, &ALL);
        assert_eq!(text(&graph), "[3 (g 1 4 2)]");
    }

    #[test]
    fn hidden_tiles_do_not_count() {
        let shown = [Tile::Stage, DETAILS, ALL[2]];
        let node = start();
        assert_eq!(text(&node.only(&shown).unwrap()), "[g (1 2)]");
        assert_eq!(text(&node.only(&[Tile::Stage]).unwrap()), "g");
        assert_eq!(node.only(&[]), None);
        // Over the hidden structure too.
        let down = push(&node, DETAILS, Direction::Down, &shown);
        assert_eq!(text(&down), "[3 g (2 4 1)]");
    }

    #[test]
    fn no_tile_is_ever_lost() {
        // Every tree a few steps away from the first one.
        let directions = [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ];
        let mut seen = vec![start()];
        let mut from = 0;
        for _ in 0..3 {
            let until = seen.len();
            for index in from..until {
                for tile in ALL {
                    let node = seen[index].clone();
                    let steps = directions.map(|direction| push(&node, tile, direction, &ALL));
                    for next in steps.into_iter().chain([turn(&node, tile, &ALL)]) {
                        let text = text(&next);
                        for name in ["g", "1", "2", "3", "4"] {
                            assert_eq!(text.matches(name).count(), 1, "{text}");
                        }
                        assert_eq!(tidy(next.clone()).as_ref(), Some(&next), "{text}");
                        if !seen.contains(&next) {
                            seen.push(next);
                        }
                    }
                }
            }
            from = until;
        }
        assert!(seen.len() > 100);
    }
}
