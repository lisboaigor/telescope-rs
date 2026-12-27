//! Where everything goes on a screen of a given size. Pure arithmetic: moving the
//! focus up and down and drawing need the same positions.

use ratatui::layout::{Rect, Size};

use crate::board::{Board, Item};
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

/// Cells on the left where only the band labels go.
const LABEL_WIDTH: u16 = 9;
/// Below this width, the windows on the right start hidden.
pub const SIDE_FROM: u16 = 130;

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

/// How close the graph is seen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Zoom {
    /// Only names, one row each: the most relations at once.
    Far,
    /// Name and one fact.
    #[default]
    Normal,
    /// Name and everything that fits in a card.
    Near,
}

impl Zoom {
    /// One step closer or farther. `None` past the last one.
    #[must_use]
    pub const fn step(self, closer: bool) -> Option<Self> {
        match (self, closer) {
            (Self::Far, true) | (Self::Near, false) => Some(Self::Normal),
            (Self::Normal, true) => Some(Self::Near),
            (Self::Normal, false) => Some(Self::Far),
            _ => None,
        }
    }

    /// Rows of a box whose name takes one line.
    #[must_use]
    pub const fn box_height(self) -> u16 {
        match self {
            Self::Far => 1,
            Self::Normal => BOX_HEIGHT,
            Self::Near => BOX_HEIGHT + 2,
        }
    }

    /// Narrowest and widest box.
    #[must_use]
    pub const fn box_widths(self) -> (u16, u16) {
        match self {
            Self::Far => (12, 24),
            Self::Normal => (16, 24),
            Self::Near => (24, 34),
        }
    }

    /// Most lines a name takes in a box.
    #[must_use]
    pub const fn name_lines(self) -> usize {
        match self {
            Self::Far => 1,
            Self::Normal => 2,
            Self::Near => 3,
        }
    }
}

/// A box in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// What it stands for.
    pub item: Item,
    /// Its row, counted over the whole board.
    pub row: usize,
    /// Place, from the top left corner of the board.
    pub area: Rect,
}

impl Placed {
    /// Column where lines arrive and leave.
    #[must_use]
    pub const fn center(&self) -> u16 {
        self.area.x + self.area.width / 2
    }
}

/// Position of every box. A band that does not fit the width takes several rows. The
/// board may be taller than the screen; then it scrolls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Boxes, row by row.
    pub boxes: Vec<Placed>,
    /// Top of each row of boxes.
    pub rows: Vec<u16>,
    /// First row of boxes of each band, as a position in `rows`. Layers that share a row have the
    /// same.
    pub bands: Vec<usize>,
    /// Between two layers that share a row: the cell, in the gap before the second one.
    pub marks: Vec<(u16, u16)>,
    /// Width of the board.
    pub width: u16,
    /// Total height.
    pub height: u16,
    /// Rows of a box whose name takes one line.
    pub box_height: u16,
    /// Rows of the boxes of each row: those of the longest name in it.
    pub heights: Vec<u16>,
}

impl Layout {
    /// Box of `item`.
    #[must_use]
    pub fn find(&self, item: Item) -> Option<&Placed> {
        self.boxes.iter().find(|placed| placed.item == item)
    }

    /// Free column to cross the rows between `upper` and `lower`, the closest to
    /// `near`. There is always one: the columns of boxes line up, with room for a line
    /// between them, and [`place`] keeps the right margin free.
    #[must_use]
    pub fn channel(&self, upper: usize, lower: usize, near: u16) -> Option<u16> {
        let is_free = |x: u16| {
            self.boxes
                .iter()
                .filter(|placed| (upper + 1..lower).contains(&placed.row))
                .all(|placed| x + 1 < placed.area.x || x > placed.area.right())
        };
        (LABEL_WIDTH..self.width.saturating_sub(1))
            .filter(|&x| is_free(x))
            .min_by_key(|x| x.abs_diff(near))
    }
}

/// Space between boxes, if there is room and if there is not. Three cells leave a free
/// column for a line to go through.
const GAPS: [u16; 2] = [5, 3];
/// Free cells on both sides of a full row, together. A line fits in the right half.
const MARGINS: u16 = 6;

/// Empty rows, from the loosest to the tightest: above the first box, between two rows of a
/// band and between two bands. One between rows is enough for the lines: all of them are of
/// the focus, so the ones that leave the boxes above and arrive at those below share it. The
/// second one between bands separates them, and leaves a row for the links inside a band.
const SPACINGS: [[u16; 3]; 3] = [[2, 2, 4], [1, 2, 3], [1, 1, 2]];

/// Places the boxes of `board` in `size`, the inside of the frame. `name` is the text each box
/// is named by. A box is as wide as its name, within the widths of the zoom, and a longer name
/// takes more lines; the boxes of a row are as tall as the tallest. All the bands share the same
/// columns, with each box in the middle of its own, and the order of the items is kept: the places
/// depend neither on the focus nor on its links. If not everything is in sight, the layers in the
/// middle that fit in the same row share it, from left to right.
#[must_use]
pub fn place(board: &Board, name: impl Fn(Item) -> String, zoom: Zoom, size: Size) -> Layout {
    let (narrowest, widest) = zoom.box_widths();
    let names: Vec<String> = board
        .bands
        .iter()
        .flat_map(|band| &band.items)
        .map(|&item| name(item))
        .collect();
    let own_width = |name: &String| (canvas::width(name) + 4).clamp(narrowest, widest);
    // The width of a column.
    let box_width = names.iter().map(own_width).max().unwrap_or(narrowest);
    let box_height = zoom.box_height();
    let per_row =
        usize::from((size.width + GAPS[1]).saturating_sub(MARGINS) / (box_width + GAPS[1])).max(1);

    // As wide as its name, and even with the column, so that all the centers line up.
    let widths: Vec<u16> = names
        .iter()
        .map(|name| {
            let own = own_width(name);
            own + (box_width - own) % 2
        })
        .collect();
    // With one column for the arrow that goes before the name seen from far.
    let tall: Vec<u16> = names
        .iter()
        .zip(&widths)
        .map(|(name, &width)| {
            let inside = width.saturating_sub(2);
            let lines = canvas::wrap(name, inside, zoom.name_lines()).len();
            box_height + lines as u16 - 1
        })
        .collect();
    let height = |rows: &[(u16, u16)]| {
        // The last row is for the links between the boxes above it.
        rows.last().map_or(0, |&(top, tall)| top + tall + 1)
    };
    let [.., tightest] = SPACINGS;
    let shared = strips(board, per_row);
    let alone = vec![1; board.bands.len()];
    // If not even the tightest one fits, it scrolls.
    let places = |strips: &[usize]| {
        let spacings = SPACINGS.into_iter();
        let mut places =
            spacings.map(|spacing| rows(board, strips, per_row, (box_height, &tall), spacing));
        places.find(|(rows, _)| height(rows) <= size.height)
    };
    let (strips, (rows, bands)) = if let Some(places) = places(&alone) {
        (alone, places)
    } else if let Some(places) = places(&shared) {
        (shared, places)
    } else {
        let places = rows(board, &shared, per_row, (box_height, &tall), tightest);
        (shared, places)
    };

    // How many boxes there are in the first row of each strip, and before each band in it.
    let mut before = Vec::with_capacity(board.bands.len());
    let mut lengths = Vec::with_capacity(board.bands.len());
    let mut left_bands = board.bands.as_slice();
    for &strip in &strips {
        let (own, others) = left_bands.split_at(strip);
        left_bands = others;
        let length: usize = own.iter().map(|band| band.items.len()).sum();
        let mut skipped = 0;
        for band in own {
            before.push(skipped);
            lengths.push(length.min(per_row));
            skipped += band.items.len();
        }
    }
    let count = lengths.iter().copied().max().unwrap_or(0);
    let (left, step) = columns(count as u16, box_width, size.width);
    // Where each band starts among all the boxes.
    let starts: Vec<usize> = board
        .bands
        .iter()
        .scan(0, |next, band| {
            let start = *next;
            *next += band.items.len();
            Some(start)
        })
        .collect();
    let boxes: Vec<Placed> = board
        .bands
        .iter()
        .zip(&bands)
        .zip(before.iter().zip(&lengths))
        .zip(&starts)
        .flat_map(|(((band, &first), (&before, &length)), &start)| {
            // In the middle of the columns; the unfinished row of a long band, below the
            // others.
            let skipped = (count - length) / 2 + before;
            let (rows, widths) = (&rows, &widths);
            band.items.iter().enumerate().map(move |(index, &item)| {
                let row = first + index / per_row;
                let width = widths[start + index];
                let column = left + (skipped + index % per_row) as u16 * step;
                let (top, tall) = rows[row];
                Placed {
                    item,
                    row,
                    area: Rect::new(column + (box_width - width) / 2, top, width, tall),
                }
            })
        })
        .collect();
    let marks = board.bands.iter().zip(&before);
    let marks = marks.filter(|&(_, &before)| before > 0);
    let marks = marks.filter_map(|(band, _)| {
        let first = band.items.first()?;
        let area = boxes.iter().find(|placed| placed.item == *first)?.area;
        // Beside the name.
        Some((area.x.checked_sub(2)?, area.y + u16::from(box_height > 1)))
    });
    Layout {
        marks: marks.collect(),
        boxes,
        width: size.width,
        height: height(&rows),
        box_height,
        heights: rows.iter().map(|&(_, tall)| tall).collect(),
        rows: rows.iter().map(|&(top, _)| top).collect(),
        bands,
    }
}

/// How many bands share each strip of rows. Only layers in the middle do, and only if all of them
/// fit in a single row.
fn strips(board: &Board, per_row: usize) -> Vec<usize> {
    let mut strips: Vec<usize> = Vec::new();
    // Boxes in the last strip, if others may still enter it.
    let mut open = None;
    for band in &board.bands {
        let count = band.items.len();
        let shared = open.map(|used: usize| used + count);
        match (strips.last_mut(), shared) {
            (Some(strip), Some(total)) if band.is_inner && total <= per_row => {
                *strip += 1;
                open = Some(total);
            }
            _ => {
                strips.push(1);
                open = band.is_inner.then_some(count);
            }
        }
    }
    strips
}

/// Top of each row of boxes and the first row of each band. An empty band takes one row of
/// text.
fn rows(
    board: &Board,
    strips: &[usize],
    per_row: usize,
    // Rows of a box with a name of one line, and of each box of the board.
    (box_height, tall): (u16, &[u16]),
    [top, inner, between]: [u16; 3],
) -> (Vec<(u16, u16)>, Vec<usize>) {
    let mut rows = Vec::new();
    let mut bands = Vec::with_capacity(board.bands.len());
    let mut y = top;
    let mut taken = 0;
    let mut left = board.bands.as_slice();
    for &strip in strips {
        let (own, others) = left.split_at(strip);
        left = others;
        bands.extend(own.iter().map(|_| rows.len()));
        let count: usize = own.iter().map(|band| band.items.len()).sum();
        if count == 0 {
            rows.push((y, box_height));
            y += 1 + inner;
        }
        // The boxes of the strip, band after band, are the next ones of the board.
        let mut heights = Vec::with_capacity(count);
        for band in own {
            // A long band starts its rows again.
            let next = tall
                .get(taken..taken + band.items.len())
                .unwrap_or_default();
            taken += band.items.len();
            for (index, &height) in next.iter().enumerate() {
                let row = index / per_row;
                match heights.get_mut(row) {
                    Some(tallest) => *tallest = height.max(*tallest),
                    None => heights.push(height),
                }
            }
        }
        for row in 0..count.div_ceil(per_row) {
            let height = heights.get(row).copied().unwrap_or(box_height);
            rows.push((y, height));
            y += height + inner;
        }
        y += between - inner;
    }
    (rows, bands)
}

/// First of `count` columns of boxes, centered, and the distance from one to the next.
fn columns(count: u16, box_width: u16, width: u16) -> (u16, u16) {
    let total = |gap: u16| count * box_width + count.saturating_sub(1) * gap;
    let gap = GAPS
        .into_iter()
        .find(|&gap| total(gap) + MARGINS <= width)
        .unwrap_or(GAPS[1]);
    (width.saturating_sub(total(gap)) / 2, box_width + gap)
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
pub fn centered(count: usize, focus: usize, rows: usize) -> std::ops::Range<usize> {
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
}
