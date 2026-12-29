//! Where the search, the lists, the themes and the keys go when they are open. Drawing them and
//! clicking on them need the same places.

use std::ops::Range;

use ratatui::layout::{Margin, Position, Rect, Size};

use crate::action::InReview;
use crate::ask::Tab;
use crate::canvas::width;
use crate::keys::{self, Section};
use crate::layout;
use crate::panel::{Button, Frame, Panel, Part};
use crate::state::SEARCH_RESULTS;
use crate::state::dialogs::{Page, ThemePicker, Tone};

/// Area of this size in the middle of `area`, or as large as it fits.
#[must_use]
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let (width, height) = (width.min(area.width), height.min(area.height));
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 3,
        width,
        height,
    }
}

/// The inside of a border.
const fn inside(area: Rect) -> Rect {
    area.inner(Margin::new(1, 1))
}

/// What is under the pointer, in a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// This row.
    Row(usize),
    /// The count of what is hidden on one side. With the focus on this row, that is in sight.
    Hidden(usize),
}

/// The visible part of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    /// Room of the rows, with the counts of what is hidden.
    pub area: Rect,
    /// Rows in sight.
    pub range: Range<usize>,
    /// All the rows.
    pub count: usize,
    /// It says how many are hidden, on rows of their own.
    pub has_counts: bool,
}

impl List {
    /// `count` rows around the one in focus, with the counts of the others.
    #[must_use]
    pub fn new(area: Rect, count: usize, focus: usize) -> Self {
        Self {
            area,
            range: layout::window(count, focus, usize::from(area.height)),
            count,
            has_counts: true,
        }
    }

    /// Whether the first row is the count of what is above.
    const fn starts_with_count(&self) -> bool {
        self.has_counts && self.range.start > 0
    }

    /// Row of the screen where a visible one goes.
    #[must_use]
    pub fn row_y(&self, index: usize) -> u16 {
        let row = index.saturating_sub(self.range.start) as u16;
        self.area.y + row + u16::from(self.starts_with_count())
    }

    /// What is under the pointer.
    #[must_use]
    pub fn at(&self, pointer: Position) -> Option<Spot> {
        if !self.area.contains(pointer) {
            return None;
        }
        let half = self.range.len() / 2 + 1;
        let row = usize::from(pointer.y - self.area.y);
        let Some(row) = row.checked_sub(usize::from(self.starts_with_count())) else {
            return Some(Spot::Hidden(self.range.start.saturating_sub(half)));
        };
        let index = self.range.start + row;
        if index < self.range.end {
            Some(Spot::Row(index))
        } else if self.has_counts && index == self.range.end && index < self.count {
            Some(Spot::Hidden((index + half).min(self.count - 1)))
        } else {
            None
        }
    }
}

/// Place of the search.
#[must_use]
pub fn search(size: Size) -> Rect {
    centered(layout::desk(size), 76, SEARCH_RESULTS as u16 + 7)
}

/// The results of the search, below what was typed.
#[must_use]
pub fn results(size: Size, found: usize) -> List {
    let inside = inside(search(size));
    let count = found.min(SEARCH_RESULTS);
    List {
        area: Rect {
            y: inside.y + 3,
            height: SEARCH_RESULTS as u16,
            ..inside
        },
        range: 0..count,
        count,
        has_counts: false,
    }
}

/// Place of the list of themes.
#[must_use]
pub fn themes(size: Size, picker: &ThemePicker) -> Rect {
    let desk = layout::desk(size);
    let height = u16::try_from(picker.all.len()).unwrap_or(u16::MAX);
    // The border, and the tabs with an empty row on each side of them.
    let height = height.saturating_add(5);
    centered(desk, 52, height.min(desk.height.saturating_sub(2)))
}

/// The themes in sight.
#[must_use]
pub fn theme_rows(size: Size, picker: &ThemePicker) -> List {
    let inside = inside(themes(size, picker));
    let area = Rect {
        y: inside.y + 3,
        height: inside.height.saturating_sub(3),
        ..inside
    };
    let count = picker.rows.len();
    List {
        area,
        range: layout::around(count, picker.selected, usize::from(area.height)),
        count,
        has_counts: false,
    }
}

/// Place of a list of answers.
#[must_use]
pub fn panel(size: Size, panel: &Panel) -> Rect {
    let desk = layout::desk(size);
    if panel.tab.is_some() {
        // Always the same size, so that the tabs do not move.
        return centered(desk, 130, desk.height - 2);
    }
    // There is a lot in each row of a review, and many of them.
    if panel.review.is_some() {
        return centered(desk, desk.width.saturating_sub(4).min(180), desk.height - 2);
    }
    // Border, summary, an empty row on each side of the rows.
    let height = u16::try_from(panel.rows.len()).unwrap_or(u16::MAX);
    let width = if panel.list.is_some() { 120 } else { 90 };
    centered(desk, width, height.saturating_add(5).min(desk.height - 2))
}

/// Columns inside of the review from which the changes are shown beside the list.
const PREVIEW_FROM: u16 = 110;

/// Column of the buttons of the review, past the labels of its header.
const LABEL: u16 = 9;

/// Rows of the review above its tabs: how things stand, the buttons and an empty one.
fn above_tabs(frame: &Frame) -> u16 {
    let head = u16::try_from(frame.head.len()).unwrap_or(0);
    let rows = head + u16::from(!frame.buttons.is_empty());
    rows.max(1) + 1
}

/// What is written on a tab of the review.
#[must_use]
pub fn tab_label(number: usize, part: Part, count: usize) -> String {
    format!(" {number} {} {count} ", part.name())
}

/// What is written for a button of the review: its key, and what it does.
#[must_use]
pub fn button_label(button: &Button) -> (String, String) {
    (format!(" {} ", button.key), format!(" {}", button.label))
}

/// The tabs of the review and their places.
#[must_use]
pub fn review_tabs(size: Size, shown: &Panel) -> Vec<(Part, usize, Rect)> {
    let Some(frame) = &shown.review else {
        return Vec::new();
    };
    let inside = inside(panel(size, shown));
    let (mut x, y) = (inside.x + 1, inside.y + above_tabs(frame));
    let tabs = frame
        .tabs
        .iter()
        .enumerate()
        .map(|(index, &(part, count))| {
            let place = Rect::new(x, y, width(&tab_label(index + 1, part, count)), 1);
            x = place.right() + 1;
            (part, count, place)
        });
    tabs.collect()
}

/// The buttons of the review and their places.
#[must_use]
pub fn review_buttons(size: Size, shown: &Panel) -> Vec<(&Button, Rect)> {
    let Some(frame) = &shown.review else {
        return Vec::new();
    };
    let inside = inside(panel(size, shown));
    let y = inside.y + above_tabs(frame).saturating_sub(2);
    let mut x = inside.x + 2 + LABEL;
    let buttons = frame.buttons.iter().map(|button| {
        let (key, label) = button_label(button);
        let place = Rect::new(x, y, width(&key) + width(&label), 1);
        x = place.right() + 3;
        (button, place)
    });
    buttons.collect()
}

/// What a click on a tab or on a button of the review asks for.
#[must_use]
pub fn review_spot(size: Size, panel: &Panel, pointer: Position) -> Option<InReview> {
    let tabs = review_tabs(size, panel);
    let tab = tabs.iter().position(|(.., place)| place.contains(pointer));
    let buttons = review_buttons(size, panel);
    let button = buttons.iter().find(|(_, place)| place.contains(pointer));
    tab.map(|index| InReview::Tab(index + 1))
        .or_else(|| button.map(|(button, _)| InReview::Button(button.key)))
}

/// Where the changes of the file in focus go: `None` on a narrow window.
#[must_use]
pub fn preview(size: Size, shown: &Panel) -> Option<Rect> {
    shown.review.as_ref()?;
    let inside = inside(panel(size, shown));
    if inside.width < PREVIEW_FROM {
        return None;
    }
    let list = answers(size, shown).area;
    Some(Rect {
        x: list.right() + 1,
        width: inside.right().saturating_sub(list.right() + 1),
        ..list
    })
}

/// Row of the screen with what the whole list says, or with what is being typed.
#[must_use]
pub fn summary_y(size: Size, panel: &Panel) -> u16 {
    let tabs = if panel.tab.is_some() { 3 } else { 0 };
    inside(self::panel(size, panel)).y + tabs
}

/// The answers in sight.
#[must_use]
pub fn answers(size: Size, panel: &Panel) -> List {
    let inside = inside(self::panel(size, panel));
    let mut width = inside.width;
    let y = match &panel.review {
        // Below the tabs and a line.
        Some(frame) => {
            // With the keys on the changes, they take more.
            if width >= PREVIEW_FROM {
                width = width * if frame.peek.is_some() { 30 } else { 48 } / 100;
            }
            inside.y + above_tabs(frame) + 2
        }
        None => summary_y(size, panel) + 2,
    };
    let area = Rect {
        y,
        width,
        height: inside.bottom().saturating_sub(y),
        ..inside
    };
    List::new(area, panel.rows.len(), panel.selected)
}

/// The tabs of a dialog and their places, on its second row.
fn tabs<T: Copy>(area: Rect, all: &[T], name: fn(T) -> &'static str) -> Vec<(T, Rect)> {
    let mut x = area.x + 3;
    let tabs = all.iter().map(|&tab| {
        let place = Rect::new(x, area.y + 2, width(name(tab)) + 2, 1);
        x = place.right() + 1;
        (tab, place)
    });
    tabs.collect()
}

/// The kinds of theme, in the list that is at `area`.
#[must_use]
pub fn theme_tabs(area: Rect) -> Vec<(Tone, Rect)> {
    tabs(area, &Tone::ALL, Tone::name)
}

/// The views of the git dialog, which is at `area`.
#[must_use]
pub fn git_tabs(area: Rect) -> Vec<(Tab, Rect)> {
    tabs(area, &Tab::ALL, Tab::name)
}

/// The pages of the keys dialog, which is at `area`.
#[must_use]
pub fn help_tabs(area: Rect) -> Vec<(Page, Rect)> {
    tabs(area, &Page::ALL, Page::name)
}

/// Place of the keys dialog. The same on every page, so that the tabs do not move.
#[must_use]
pub fn help(size: Size) -> Rect {
    let rows = |page: &Page| {
        let height = |sections: &[Section]| {
            let rows = sections.iter().map(|section| section.keys.len() + 2);
            rows.sum::<usize>()
        };
        keys::sections(*page).map(height).into_iter().max()
    };
    let rows = Page::ALL.iter().filter_map(rows).max().unwrap_or(0);
    let height = u16::try_from(rows).unwrap_or(0) + 6;
    centered(layout::desk(size), 112, height)
}

/// Cells for the keys, before what they do.
pub const KEYS: u16 = 19;

/// A row of the keys dialog.
#[derive(Debug, Clone)]
pub struct HelpRow {
    /// The section it is in.
    pub section: &'static Section,
    /// Where.
    pub area: Rect,
    /// Each key and its place. None on the title of the section.
    pub keys: Vec<(&'static str, Rect)>,
    /// What they do, or the title.
    pub text: &'static str,
}

/// The rows of a page of the keys dialog.
#[must_use]
pub fn help_rows(size: Size, page: Page) -> Vec<HelpRow> {
    let inside = inside(help(size));
    let half = inside.width / 2;
    let columns = [inside.x + 2, inside.x + half + 1];
    let mut rows = Vec::new();
    for (sections, x) in keys::sections(page).into_iter().zip(columns) {
        let mut area = Rect::new(x, inside.y + 3, half.saturating_sub(3), 1);
        for section in sections {
            rows.push(HelpRow {
                section,
                area,
                keys: Vec::new(),
                text: section.title,
            });
            for (keys, text) in section.keys {
                area.y += 1;
                if area.y >= inside.bottom() {
                    break;
                }
                let mut x = area.x;
                let keys = keys.iter().map(|&key| {
                    let place = Rect::new(x, area.y, width(key) + 2, 1);
                    x = place.right() + 1;
                    (key, place)
                });
                rows.push(HelpRow {
                    section,
                    area,
                    keys: keys.collect(),
                    text,
                });
            }
            area.y += 2;
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_says_what_is_under_the_pointer() {
        let list = List::new(Rect::new(10, 5, 20, 6), 10, 5);
        assert_eq!(list.range, 3..7);
        let at = |y| list.at(Position::new(12, y));
        assert_eq!(at(4), None);
        assert_eq!(at(5), Some(Spot::Hidden(0)));
        assert_eq!(at(6), Some(Spot::Row(3)));
        assert_eq!(list.row_y(3), 6);
        assert_eq!(at(9), Some(Spot::Row(6)));
        assert_eq!(at(10), Some(Spot::Hidden(9)));
        assert_eq!(at(11), None);
        assert_eq!(list.at(Position::new(9, 6)), None);
    }
}
