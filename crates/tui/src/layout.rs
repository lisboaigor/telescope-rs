//! Where everything goes on a screen of a given size. Pure arithmetic: moving the
//! focus up and down and drawing need the same positions.

use ratatui::layout::{Rect, Size};

use crate::canvas;

/// Smallest screen the drawing fits in. Below it, only a notice with the current and
/// the required size.
pub const MIN_SIZE: Size = Size {
    width: 100,
    height: 30,
};

/// Whether there is room to draw.
#[must_use]
pub const fn fits(size: Size) -> bool {
    size.width >= MIN_SIZE.width && size.height >= MIN_SIZE.height
}

/// Rows of a box.
pub const BOX_HEIGHT: u16 = 4;

/// Below this width, the windows on the right start hidden.
pub const SIDE_FROM: u16 = 130;
/// The same on the screen of a level, which says the essential by itself.
pub const SIDE_OF_LEVEL_FROM: u16 = 190;

/// Width of the windows on the right: wider screens show more of the code.
#[must_use]
pub fn side_width(width: u16) -> u16 {
    (width.saturating_sub(10) / 3).clamp(40, 80)
}

/// Room for the graph and the windows: the first row is for the title, the last one for
/// the footer, and the one before it stays empty.
#[must_use]
pub fn desk(size: Size) -> Rect {
    Rect::new(0, 1, size.width, size.height.saturating_sub(3))
}

/// First row.
#[must_use]
pub fn title(size: Size) -> Rect {
    Rect::new(0, 0, size.width, 1)
}

/// Last row.
#[must_use]
pub fn footer(size: Size) -> Rect {
    Rect::new(0, size.height.saturating_sub(1), size.width, 1)
}

/// Size of what is drawn, in rows, and of what is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    /// Rows of the whole drawing, with some empty ones at the end if its last part would
    /// start in the middle of a card.
    pub height: u16,
    /// Rows on the screen.
    pub visible: u16,
    /// First row in sight until the user looks around.
    pub start: u16,
}

impl Extent {
    /// First visible row, `moved` rows away from where it starts.
    #[must_use]
    pub fn top(self, moved: i32) -> u16 {
        let last = self.height.saturating_sub(self.visible);
        let top = (i32::from(self.start) + moved).clamp(0, i32::from(last));
        u16::try_from(top).unwrap_or(last)
    }

    /// `moved` after `rows` more, without going past the ends: coming back takes effect at
    /// once.
    #[must_use]
    pub fn moved(self, moved: i32, rows: i32) -> i32 {
        let top = i32::from(self.top(moved)) + rows;
        let last = i32::from(self.height.saturating_sub(self.visible));
        top.clamp(0, last) - i32::from(self.top(0))
    }
}

/// First row that leaves `middle` in the middle, as far as the drawing goes.
#[must_use]
pub fn centered(middle: u16, height: u16, visible: u16) -> u16 {
    let last = height.saturating_sub(visible);
    middle.saturating_sub(visible / 2).min(last)
}

/// Width of the window that lists the folder, on the screens of a file.
pub const LIST_WIDTH: u16 = 25;

/// Cards of different sizes, in rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cards {
    /// Place of each card, from the top left corner.
    pub places: Vec<Rect>,
    /// Rows of the head of each card.
    pub heads: Vec<u16>,
    /// Total height.
    pub height: u16,
}

/// Cells on the left of the cards, for the line that feeds the rows.
const SPINE_WIDTH: u16 = 3;
/// Rows above the first card: the card of the file and the line that leaves it.
const FILE_ROWS: u16 = BOX_HEIGHT + 2;
/// Narrowest and widest card.
const CARD_WIDTHS: (u16, u16) = (20, 36);

/// Places one card for each group of symbols, given as the name of its head, how many rows it
/// has besides the head and the width of its longest member. A card is as wide as its own texts,
/// within limits, and a long name of a head takes two lines.
#[must_use]
pub fn cards(groups: &[(String, usize, u16)], width: u16) -> Cards {
    let room = width.saturating_sub(SPINE_WIDTH + 1);
    let (narrowest, widest) = CARD_WIDTHS;
    // Two beside each other, at least.
    let widest = widest.min(room.saturating_sub(2) / 2);
    let mut places = Vec::with_capacity(groups.len());
    let mut heads = Vec::with_capacity(groups.len());
    let mut top = FILE_ROWS;
    let (mut x, mut tallest) = (0, 0);
    for (name, members, longest) in groups {
        let card = (canvas::width(name).max(*longest) + 4)
            .max(narrowest)
            .min(widest);
        let lines = canvas::wrap(name, card.saturating_sub(2), 2).len() as u16;
        let head = BOX_HEIGHT + lines - 1;
        let height = match *members {
            0 => head,
            // A divider between the head and the members.
            count => head + 1 + u16::try_from(count).unwrap_or(u16::MAX / 2),
        };
        if x > 0 && x + card > room {
            // An empty row, the line and the next cards.
            top = top.saturating_add(tallest + 2);
            (x, tallest) = (0, 0);
        }
        places.push(Rect::new(SPINE_WIDTH + x, top, card, height));
        heads.push(head);
        x += card + 2;
        tallest = tallest.max(height);
    }
    Cards {
        height: top.saturating_add(tallest + 1),
        places,
        heads,
    }
}

/// The part of a list that is visible: `rows` rows, with `focus` in sight. If not all
/// of it fits, the first and last rows are left for the counts of what is hidden.
#[must_use]
pub fn window(count: usize, focus: usize, rows: usize) -> std::ops::Range<usize> {
    if count <= rows {
        return 0..count;
    }
    let visible = rows.saturating_sub(2).max(1);
    let start = focus
        .saturating_sub(visible / 2)
        .min(count.saturating_sub(visible));
    start..(start + visible).min(count)
}

/// The rows of a text in sight, with `focus` in the middle, without counts of the rest.
#[must_use]
pub fn around(count: usize, focus: usize, rows: usize) -> std::ops::Range<usize> {
    let start = focus
        .saturating_sub(rows / 2)
        .min(count.saturating_sub(rows));
    start..(start + rows).min(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_follows_the_focus() {
        assert_eq!(window(5, 4, 5), 0..5);
        assert_eq!(window(10, 0, 6), 0..4);
        assert_eq!(window(10, 5, 6), 3..7);
        assert_eq!(window(10, 9, 6), 6..10);
        assert_eq!(window(10, 9, 0), 9..10);
    }

    #[test]
    fn looking_around_stops_at_the_ends() {
        let extent = Extent {
            height: 100,
            visible: 20,
            start: 40,
        };
        assert_eq!(extent.top(0), 40);
        assert_eq!(extent.moved(0, 1000), 40);
        assert_eq!(extent.top(extent.moved(0, 1000)), 80);
        assert_eq!(extent.top(extent.moved(extent.moved(0, 1000), -1)), 79);
        let small = Extent {
            height: 5,
            start: 0,
            ..extent
        };
        assert_eq!(small.moved(0, 3), 0);
    }
}
