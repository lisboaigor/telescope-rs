//! The other format of a level made of folders and files: a graph of cards on a canvas, in
//! layers, with the lines of the focus. It shows the same [`Levels`] as the rows. Moving,
//! clicking and drawing need the same places (ADR 0010).

use std::collections::BTreeMap;

use ratatui::layout::{Margin, Position, Rect};
use telescope_rs_core::model::Project;
use telescope_rs_core::query::{LevelId, Levels, Neighbor};

use crate::action::Direction;
use crate::layout::{Extent, centered};
use crate::selection::{is_graph, on_level};
use crate::state::App;
use crate::{axis, canvas, names};

/// Cells on the left where only the labels of the layers go.
const LABEL: u16 = 9;
/// Narrowest and widest card.
const CARD_WIDTHS: (u16, u16) = (16, 26);
/// Rows of a card with a name of one line.
const CARD_HEIGHT: u16 = 4;
/// Space between cards. Three cells leave a free column for a line to go through.
const GAP: u16 = 3;
/// Rows above the graph: the path, the kind of each step and the pin.
const HEAD: u16 = 3;

/// A card in its place, from the top left corner of the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Card {
    /// What it stands for.
    pub level: LevelId,
    /// Its row, counted over the whole drawing.
    pub row: usize,
    /// Place.
    pub area: Rect,
}

impl Card {
    /// Column where lines arrive and leave.
    #[must_use]
    pub const fn center(&self) -> u16 {
        self.area.x + self.area.width / 2
    }
}

/// Everything on the graph, in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    /// The open level.
    pub open: LevelId,
    /// The card in focus.
    pub focus: LevelId,
    /// Cards, row by row.
    pub cards: Vec<Card>,
    /// Name of each layer and the row of the drawing it starts on.
    pub labels: Vec<(u16, String)>,
    /// The cards linked to the focus.
    pub relations: BTreeMap<LevelId, Neighbor>,
    /// Cards one step further: who uses its users (`false`), and what is used by what it uses
    /// (`true`).
    pub near: BTreeMap<LevelId, bool>,
    /// Width of the drawing.
    pub width: u16,
    /// Height of the drawing.
    pub height: u16,
    /// Room of the drawing on the screen.
    pub room: Rect,
}

impl Graph {
    /// The card of a level.
    #[must_use]
    pub fn find(&self, level: LevelId) -> Option<&Card> {
        self.cards.iter().find(|card| card.level == level)
    }

    /// Free column to cross the rows between `upper` and `lower`, the closest to `near`.
    #[must_use]
    pub fn channel(&self, upper: usize, lower: usize, near: u16) -> Option<u16> {
        let is_free = |x: u16| {
            let mut between = self.cards.iter();
            between.all(|card| {
                !(upper + 1..lower).contains(&card.row)
                    || x + 1 < card.area.x
                    || x > card.area.right()
            })
        };
        (LABEL..self.width.saturating_sub(1))
            .filter(|&x| is_free(x))
            .min_by_key(|x| x.abs_diff(near))
    }

    /// The card under the pointer, on the drawing from row `top` on.
    #[must_use]
    pub fn at(&self, pointer: Position, top: u16) -> Option<LevelId> {
        if !self.room.contains(pointer) {
            return None;
        }
        let point = Position::new(pointer.x - self.room.x, pointer.y - self.room.y + top);
        let mut cards = self.cards.iter();
        cards
            .find(|card| card.area.contains(point))
            .map(|card| card.level)
    }

    /// The card to go to: beside the focus on its row, wrapping around, or the closest one on
    /// the row above or below.
    #[must_use]
    pub fn beside(&self, direction: Direction) -> LevelId {
        let Some(focus) = self.find(self.focus) else {
            return self.focus;
        };
        let found = match direction {
            Direction::Left | Direction::Right => {
                let row: Vec<&Card> = self.cards.iter().filter(|c| c.row == focus.row).collect();
                let at = row.iter().position(|card| card.level == self.focus);
                let step = if direction == Direction::Left {
                    row.len() - 1
                } else {
                    1
                };
                at.map(|at| row[(at + step) % row.len()].level)
            }
            Direction::Up | Direction::Down => {
                let row = if direction == Direction::Up {
                    focus.row.checked_sub(1)
                } else {
                    Some(focus.row + 1)
                };
                let cards = self.cards.iter().filter(|card| Some(card.row) == row);
                cards
                    .min_by_key(|card| card.center().abs_diff(focus.center()))
                    .map(|card| card.level)
            }
        };
        found.unwrap_or(self.focus)
    }

    /// Whether no card is on this row of the drawing.
    fn is_between_cards(&self, row: u16) -> bool {
        !self
            .cards
            .iter()
            .any(|card| (card.area.y..card.area.bottom()).contains(&row))
    }

    /// How much of the drawing is in sight: the focus is in the middle and, at the top, no card
    /// is cut.
    #[must_use]
    pub fn extent(&self) -> Extent {
        let visible = self.room.height;
        let focus = self.find(self.focus).map(|card| card.area);
        let middle = focus.map_or(0, |area| area.y + area.height / 2);
        let mut start = centered(middle, self.height, visible);
        while start > 0 && !self.is_between_cards(start) {
            start -= 1;
        }
        Extent {
            height: self.height,
            visible,
            start,
        }
    }
}

/// The graph on the screen. `None` on the other screens and formats.
#[must_use]
pub fn graph(app: &App) -> Option<Graph> {
    if !is_graph(app) {
        return None;
    }
    let (project, (levels, focus, ..)) = (app.project.as_ref()?, on_level(app)?);
    let open = levels.get(focus).parent?;
    let inside = crate::windows::stage(app).inner(Margin::new(1, 1));
    let bottom = axis::axis(app)?.strip.map_or(inside.bottom(), |it| it.y);
    let room = Rect {
        y: inside.y + HEAD,
        height: bottom.saturating_sub(inside.y + HEAD),
        ..inside
    };
    Some(place(project, levels, open, focus, room))
}

/// `2 of 7`, or `11/19` where that does not fit beside the cards.
fn numbered(layer: usize, count: usize) -> String {
    let long = format!("{layer} of {count}");
    if canvas::width(&long) <= LABEL - 2 {
        long
    } else {
        format!("{layer}/{count}")
    }
}

/// The layers of a level, each with its name, and at the end those without links.
fn bands(project: &Project, levels: &Levels, open: LevelId) -> Vec<(String, Vec<LevelId>)> {
    let order = levels.order(open);
    let count = order.layers.len();
    let names = &project.layering.names;
    let are_named = levels.are_layers_named(open);
    let layers = order.layers.iter().enumerate().map(|(index, layer)| {
        let name = match names
            .get(index)
            .filter(|name| are_named && !name.is_empty())
        {
            Some(name) => name.clone(),
            None if index == 0 => "Entries".into(),
            None if index + 1 == count => "Base".into(),
            None => numbered(index + 1, count),
        };
        (canvas::fit(&name, LABEL - 2), layer.clone())
    });
    let mut bands: Vec<_> = layers.collect();
    if !order.apart.is_empty() {
        let label = if bands.is_empty() { "" } else { "Apart" };
        bands.push((label.into(), order.apart.clone()));
    }
    bands
}

fn relations(levels: &Levels, open: LevelId, level: LevelId) -> BTreeMap<LevelId, Neighbor> {
    let neighbors = levels.neighbors(level).iter();
    let beside = neighbors.filter(|it| levels.get(it.level).parent == Some(open));
    beside.map(|it| (it.level, *it)).collect()
}

fn place(project: &Project, levels: &Levels, open: LevelId, focus: LevelId, room: Rect) -> Graph {
    let relations = relations(levels, open, focus);
    let mut near = BTreeMap::new();
    for users in [false, true] {
        // What is used first, so that a user wins.
        let is_used = !users;
        for (&level, _) in relations
            .iter()
            .filter(|(_, it)| if is_used { it.uses > 0 } else { it.used_by > 0 })
        {
            for (&other, it) in &self::relations(levels, open, level) {
                let is_that_way = if is_used { it.uses > 0 } else { it.used_by > 0 };
                if is_that_way && other != focus && !relations.contains_key(&other) {
                    near.insert(other, is_used);
                }
            }
        }
    }

    let bands = bands(project, levels, open);
    let (narrowest, widest) = CARD_WIDTHS;
    let names: Vec<String> = bands
        .iter()
        .flat_map(|(_, level)| level)
        .map(|&level| names::title(project, levels, level))
        .collect();
    let longest = names.iter().map(|name| canvas::width(name) + 4).max();
    let column = longest.unwrap_or(narrowest).clamp(narrowest, widest);
    let free = room.width.saturating_sub(LABEL);
    let per_row = usize::from((free + GAP) / (column + GAP)).max(1);
    let count = bands.iter().map(|(_, b)| b.len().min(per_row)).max();
    let count = count.unwrap_or(0) as u16;
    let taken = count * column + count.saturating_sub(1) * GAP;
    let left = LABEL + free.saturating_sub(taken) / 2;

    let mut cards = Vec::new();
    let mut labels = Vec::new();
    let (mut y, mut row) = (1, 0);
    let mut names = names.iter();
    for (label, band) in bands {
        labels.push((y, label));
        let length = band.len().min(per_row) as u16;
        let skipped = count.saturating_sub(length) / 2;
        for chunk in band.chunks(per_row) {
            let own: Vec<&String> = names.by_ref().take(chunk.len()).collect();
            // The cards of a row are as tall as the tallest, so that no line runs over a name.
            let lines = own
                .iter()
                .map(|name| canvas::wrap(name, column - 2, 2).len() as u16);
            let height = CARD_HEIGHT + lines.max().unwrap_or(1) - 1;
            for (index, &level) in chunk.iter().enumerate() {
                let x = left + (skipped + index as u16) * (column + GAP);
                let area = Rect::new(x, y, column, height);
                cards.push(Card { level, row, area });
            }
            y += height + 1;
            row += 1;
        }
        y += 1;
    }
    Graph {
        open,
        focus,
        cards,
        labels,
        relations,
        near,
        width: room.width,
        height: y.saturating_sub(1),
        room,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_of_layers_fit_beside_the_cards() {
        assert_eq!(numbered(2, 7), "2 of 7");
        assert_eq!(numbered(6, 16), "6 of 16");
        assert_eq!(numbered(11, 19), "11/19");
    }
}
