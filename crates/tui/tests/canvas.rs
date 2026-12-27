//! Acceptance criteria for the drawing. Remove the `#[ignore]` when you reach the
//! iteration it names.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use telescope_rs_tui::canvas::{Point, Stroke, Weight, draw_tree};

#[test]
fn strokes_merge_into_one_glyph() {
    let vertical = Stroke::UP.with(Stroke::DOWN);
    assert_eq!(vertical.glyph(), '│');
    assert_eq!(
        Stroke::LEFT.with(Stroke::RIGHT).with(Stroke::UP).glyph(),
        '┴'
    );
    assert_eq!(vertical.with(Stroke::LEFT).with(Stroke::RIGHT).glyph(), '┼');
    assert_eq!(Stroke::default().glyph(), ' ');
}

#[test]
fn tree_connects_one_to_many() {
    let mut buffer = Buffer::empty(Rect::new(0, 0, 9, 3));
    let to = [
        Point { x: 0, y: 2 },
        Point { x: 4, y: 2 },
        Point { x: 8, y: 2 },
    ];
    draw_tree(&mut buffer, Point { x: 4, y: 0 }, 1, &to, Style::new());
    assert_eq!(
        buffer,
        Buffer::with_lines(["    │    ", "┌───┼───┐", "│   │   │"])
    );
}

#[test]
fn the_strongest_line_shows_where_they_share_a_cell() {
    let across = Stroke::LEFT.with(Stroke::RIGHT);
    let weak = across.drawn(Weight::Weak);
    assert_eq!(weak.glyph(), '┄');
    assert_eq!(weak.with(across).glyph(), '─');
    assert_eq!(across.drawn(Weight::Strong).with(weak).glyph(), '━');
    let up = Stroke::UP.drawn(Weight::Strong);
    assert_eq!(across.with(up).glyph(), '┸');
    assert_eq!(up.glyph(), '┃');
    // A dotted line has no corners of its own.
    let corner = Stroke::UP.with(Stroke::LEFT).drawn(Weight::Weak);
    assert_eq!(corner.glyph(), '┘');
}
