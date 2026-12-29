//! Draws cards, windows and lines with characters.
//!
//! Lines that cross add up: each cell stores in which directions it has a stroke,
//! and the character comes from that sum. Same technique as the prototype (`LINE`
//! table).

use std::collections::BTreeMap;

use ratatui::buffer::Buffer;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use ratatui::widgets::{Clear, Widget};

use crate::theme::{self, Theme};

/// How strong a link is, and so its line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// Dotted.
    Weak,
    /// Thin.
    #[default]
    Normal,
    /// Thick.
    Strong,
}

impl Weight {
    /// Strength of a link next to the strongest one of its list. With few imports in all of them
    /// there is nothing to tell apart.
    #[must_use]
    pub const fn relative(own: u32, strongest: u32) -> Self {
        if strongest >= 5 && own * 2 >= strongest {
            Self::Strong
        } else if strongest >= 10 && own * 10 <= strongest {
            Self::Weak
        } else {
            Self::Normal
        }
    }
}

/// Directions in which a cell has a stroke, summed as bits, and how strong each one is: the next
/// four bits say which are at least thin, and the last ones which are thick. Where lines share a
/// stretch, the strongest one shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stroke(pub u16);

/// Characters by the strength of each direction, 0 to 2: up, down, left and right, as the digits
/// of a number in base 3.
const GLYPHS: [char; 81] = [
    ' ', '╶', '╺', '╴', '─', '╼', '╸', '╾', '━', '╷', '┌', '┍', '┐', '┬', '┮', '┑', '┭', '┯', '╻',
    '┎', '┏', '┒', '┰', '┲', '┓', '┱', '┳', '╵', '└', '┕', '┘', '┴', '┶', '┙', '┵', '┷', '│', '├',
    '┝', '┤', '┼', '┾', '┥', '┽', '┿', '╽', '┟', '┢', '┧', '╁', '╆', '┪', '╅', '╈', '╹', '┖', '┗',
    '┚', '┸', '┺', '┛', '┹', '┻', '╿', '┞', '┡', '┦', '╀', '╄', '┩', '╃', '╇', '┃', '┠', '┣', '┨',
    '╂', '╊', '┫', '╉', '╋',
];

impl Stroke {
    /// Up.
    pub const UP: Self = Self(0x11);
    /// Down.
    pub const DOWN: Self = Self(0x22);
    /// Left.
    pub const LEFT: Self = Self(0x44);
    /// Right.
    pub const RIGHT: Self = Self(0x88);

    /// Both strokes together.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The same directions, as strong as `weight`.
    #[must_use]
    pub const fn drawn(self, weight: Weight) -> Self {
        let directions = self.0 & 0b1111;
        Self(match weight {
            Weight::Weak => directions,
            Weight::Normal => directions | directions << 4,
            Weight::Strong => directions | directions << 4 | directions << 8,
        })
    }

    /// Whether it goes in all the directions of `other`.
    #[must_use]
    pub const fn goes(self, other: Self) -> bool {
        self.0 & other.0 & 0b1111 == other.0 & 0b1111
    }

    /// Strength in a direction. `None` if it does not go there.
    #[must_use]
    pub const fn weight(self, direction: Self) -> Option<Weight> {
        let directions = direction.0 & 0b1111;
        if self.0 & directions == 0 {
            None
        } else if self.0 >> 8 & directions != 0 {
            Some(Weight::Strong)
        } else if self.0 >> 4 & directions != 0 {
            Some(Weight::Normal)
        } else {
            Some(Weight::Weak)
        }
    }

    /// Character of the sum: `UP + DOWN` is `│`, `UP + LEFT + RIGHT` is `┴`. Only straight lines
    /// can be dotted.
    #[must_use]
    pub fn glyph(self) -> char {
        let is_along = |a: Self, b: Self| self.0 != 0 && self.0 & !a.with(b).0 == 0;
        if is_along(Self::LEFT, Self::RIGHT) && self.0 >> 4 == 0 {
            return '┄';
        }
        if is_along(Self::UP, Self::DOWN) && self.0 >> 4 == 0 {
            return '┆';
        }
        let digit = |direction| match self.weight(direction) {
            None => 0,
            Some(Weight::Strong) => 2,
            Some(_) => 1,
        };
        let directions = [Self::UP, Self::DOWN, Self::LEFT, Self::RIGHT];
        let index = directions
            .into_iter()
            .fold(0, |index, direction| index * 3 + digit(direction));
        match GLYPHS[index] {
            // A line does not end in the middle of a cell.
            '╵' | '╷' => '│',
            '╴' | '╶' => '─',
            '╹' | '╻' | '╿' | '╽' => '┃',
            '╸' | '╺' | '╾' | '╼' => '━',
            glyph => glyph,
        }
    }
}

/// Point on the screen, in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    /// Column.
    pub x: u16,
    /// Row.
    pub y: u16,
}

/// Lines not drawn yet, which add up where they meet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lines {
    /// Stroke and style of each cell.
    pub cells: BTreeMap<Point, (Stroke, Style)>,
    /// Stretch that lines of different colors share.
    pub shared: Style,
    /// Strength of the lines that come next.
    pub weight: Weight,
}

impl Lines {
    /// No lines yet.
    #[must_use]
    pub fn new(theme: &Theme) -> Self {
        Self {
            cells: BTreeMap::new(),
            shared: Style::new().fg(theme.soft),
            weight: Weight::default(),
        }
    }

    /// Adds a stroke to one cell. A cell has a single color: where lines of different ones
    /// meet it is neutral, because either color would hide the other line.
    pub fn mark(&mut self, x: u16, y: u16, stroke: Stroke, style: Style) {
        let cell = self
            .cells
            .entry(Point { x, y })
            .or_insert((Stroke::default(), style));
        let style = if cell.1 == style { style } else { self.shared };
        *cell = (cell.0.with(stroke.drawn(self.weight)), style);
    }

    /// Horizontal line on row `y`, both ends included.
    pub fn horizontal(&mut self, y: u16, from: u16, to: u16, style: Style) {
        for x in from.min(to)..from.max(to) {
            self.mark(x, y, Stroke::RIGHT, style);
            self.mark(x + 1, y, Stroke::LEFT, style);
        }
    }

    /// Vertical line on column `x`, both ends included.
    pub fn vertical(&mut self, x: u16, from: u16, to: u16, style: Style) {
        if from == to {
            self.mark(x, from, Stroke::UP, style);
        }
        for y in from.min(to)..from.max(to) {
            self.mark(x, y, Stroke::DOWN, style);
            self.mark(x, y + 1, Stroke::UP, style);
        }
    }

    /// Joins the lines that arrive at a card, already drawn, to the line around it.
    pub fn join(&self, buffer: &mut Buffer, card: Rect) {
        if card.height == 1 {
            return;
        }
        let sides = [
            (card.y.wrapping_sub(1), card.y, Stroke::DOWN, Stroke::UP),
            (card.bottom(), card.bottom() - 1, Stroke::UP, Stroke::DOWN),
        ];
        for (outside, edge, towards, away) in sides {
            for x in card.x + 1..card.right().saturating_sub(1) {
                let Some((stroke, style)) = self.cells.get(&Point { x, y: outside }) else {
                    continue;
                };
                // Either it points to the card or it is the end of a straight line.
                let is_end = stroke.0 & 0b1111 == away.0 & 0b1111;
                let arrives = stroke.goes(towards) || is_end;
                let weight = stroke.weight(towards).or(stroke.weight(away));
                let border = Stroke::LEFT.with(Stroke::RIGHT);
                let glyph = away.drawn(weight.unwrap_or_default()).with(border).glyph();
                if let Some(cell) = buffer.cell_mut((x, edge)).filter(|_| arrives) {
                    cell.set_char(glyph).set_style(*style);
                }
            }
        }
    }

    /// Writes the characters. Whatever is outside the buffer is left out.
    pub fn draw(&self, buffer: &mut Buffer) {
        for (point, (stroke, style)) in &self.cells {
            if let Some(cell) = buffer.cell_mut((point.x, point.y)) {
                cell.set_char(stroke.glyph()).set_style(*style);
            }
        }
    }
}

/// Border of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Border {
    /// `╭─╮`: at rest.
    Plain,
    /// `┏━┓`: active.
    Heavy,
}

/// Fills the deepest plane: a faint grid over a gradient or, with few colors, over a single one.
pub fn draw_space(buffer: &mut Buffer, area: Rect, few_colors: bool, theme: &Theme) {
    let bottom = if few_colors {
        theme.background
    } else {
        theme.horizon
    };
    for y in area.y..area.bottom() {
        let share = f64::from(y - area.y) / f64::from(area.height.max(1));
        let depth = theme::blend(theme.background, bottom, share);
        let row = Rect::new(area.x, y, area.width, 1);
        buffer.set_style(row, Style::new().fg(theme.text).bg(depth));
        if (y - area.y) % 3 == 0 {
            for x in (area.x + 3..area.right()).step_by(6) {
                write(buffer, x, y, "·", Style::new().fg(theme.grid));
            }
        }
    }
}

/// Columns on each side of a dot of the grid that have to be empty for it to stay.
const ROOM_OF_A_DOT: u16 = 2;

/// Takes out the dots of the grid that fell beside what was drawn over them, or on a surface such
/// as a card: they would read as part of it. The first column of `area` has nothing but space.
pub fn clear_crowded_dots(buffer: &mut Buffer, area: Rect, theme: &Theme) {
    let area = area.intersection(buffer.area);
    let is_dot = |cell: &ratatui::buffer::Cell| cell.symbol() == "·" && cell.fg == theme.grid;
    let mut crowded = Vec::new();
    for y in area.y..area.bottom() {
        let space = buffer[(area.x, y)].bg;
        for x in area.x..area.right() {
            if !is_dot(&buffer[(x, y)]) {
                continue;
            }
            let from = x.saturating_sub(ROOM_OF_A_DOT).max(area.x);
            let to = x.saturating_add(ROOM_OF_A_DOT + 1).min(area.right());
            let is_beside = (from..to).any(|x| {
                let cell = &buffer[(x, y)];
                cell.symbol() != " " && !is_dot(cell)
            });
            if is_beside || buffer[(x, y)].bg != space {
                crowded.push((x, y));
            }
        }
    }
    for position in crowded {
        buffer[position].set_symbol(" ");
    }
}

/// Darkens a whole plane, so that what floats over it stands out.
pub fn dim(buffer: &mut Buffer, area: Rect, theme: &Theme) {
    mix(buffer, area, theme.veil, 0.55);
}

fn mix(buffer: &mut Buffer, area: Rect, color: Color, share: f64) {
    for position in area.intersection(buffer.area).positions() {
        if let Some(cell) = buffer.cell_mut(position) {
            cell.fg = theme::blend(cell.fg, color, share);
            cell.bg = theme::blend(cell.bg, color, share);
        }
    }
}

/// Empty card: border and background.
pub fn draw_card(buffer: &mut Buffer, area: Rect, border: Border, color: Color, fill: Color) {
    let visible = area.intersection(buffer.area);
    // Nothing of what is under it may show through, bold text included.
    Clear.render(visible, buffer);
    buffer.set_style(visible, Style::new().bg(fill));
    draw_border(buffer, area, border, Style::new().fg(color));
}

/// Only the line, over whatever background there is.
fn draw_border(buffer: &mut Buffer, area: Rect, border: Border, style: Style) {
    let [
        top_left,
        top_right,
        bottom_left,
        bottom_right,
        horizontal,
        vertical,
    ] = match border {
        Border::Plain => ["╭", "╮", "╰", "╯", "─", "│"],
        Border::Heavy => ["┏", "┓", "┗", "┛", "━", "┃"],
    };
    let line = horizontal.repeat(usize::from(area.width.saturating_sub(2)));
    let (right, bottom) = (
        area.right().saturating_sub(1),
        area.bottom().saturating_sub(1),
    );
    for y in area.y + 1..bottom {
        write(buffer, area.x, y, vertical, style);
        write(buffer, right, y, vertical, style);
    }
    let top = format!("{top_left}{line}{top_right}");
    write(buffer, area.x, area.y, &top, style);
    let edge = format!("{bottom_left}{line}{bottom_right}");
    write(buffer, area.x, bottom, &edge, style);
}

/// Node: a thin line and a row of centered text for each of `texts`; whatever does not fit
/// ends in `…`. There is no fill: the line runs through the middle of its cells and a cell
/// has a single background, so a fill would either go past the line or stop short of it.
/// One row tall there is no room for a line, and `fill` takes its place.
pub fn draw_box(buffer: &mut Buffer, area: Rect, texts: &[Span<'_>], line: Color, fill: Color) {
    let has_line = area.height > 1;
    for position in area.intersection(buffer.area).positions() {
        if let Some(cell) = buffer.cell_mut(position) {
            // Nothing of what is under it may show through, bold text included.
            let background = if has_line { cell.bg } else { fill };
            cell.reset();
            cell.set_bg(background);
        }
    }
    let margin = u16::from(has_line);
    if has_line {
        draw_border(buffer, area, Border::Plain, Style::new().fg(line));
    }
    let rows = area.y + margin..area.bottom().saturating_sub(margin);
    for (y, text) in rows.zip(texts) {
        let content = centered(&text.content, area.width.saturating_sub(2 * margin));
        write(buffer, area.x + margin, y, &content, text.style);
    }
}

/// Window: surface and a border that goes of two colors. The active one
/// has a heavy border. Returns the inside.
pub fn draw_window(
    buffer: &mut Buffer,
    area: Rect,
    title: &str,
    number: Option<u8>,
    is_active: bool,
    accents: [Color; 2],
    theme: &Theme,
) -> Rect {
    let border = if is_active {
        Border::Heavy
    } else {
        Border::Plain
    };
    draw_card(buffer, area, border, accents[0], theme.window);
    let last = f64::from(area.width.saturating_sub(1).max(1));
    for position in area.intersection(buffer.area).positions() {
        let share = f64::from(position.x - area.x) / last;
        if let Some(cell) = buffer.cell_mut(position) {
            let color = theme::blend(accents[0], accents[1], share);
            // At rest, the border does not compete with the focused card.
            cell.fg = if is_active {
                color
            } else {
                theme::blend(theme.window, color, 0.6)
            };
        }
    }
    let style = Style::new().fg(theme.text).bg(theme.window);
    let title = format!(" {} ", fit(title, area.width.saturating_sub(10)));
    write(buffer, area.x + 2, area.y, &title, style.bold());
    if let Some(number) = number {
        let x = area.right().saturating_sub(5);
        write(
            buffer,
            x,
            area.y,
            &format!(" {number} "),
            style.fg(theme.dim),
        );
    }
    area.inner(Margin::new(1, 1))
}

/// Copies to `area` a drawing `height` rows tall, from row `scroll` on. What is behind it
/// does not scroll. Says in the right corners when there is more.
pub fn draw_scrolled(
    buffer: &mut Buffer,
    area: Rect,
    height: u16,
    scroll: u16,
    theme: &Theme,
    draw: impl FnOnce(&mut Buffer),
) {
    let mut whole = Buffer::empty(Rect::new(0, 0, area.width, height.max(area.height)));
    for y in 0..area.height {
        for x in 0..area.width {
            whole[(x, y + scroll)] = buffer[(area.x + x, area.y + y)].clone();
        }
    }
    draw(&mut whole);
    for y in 0..area.height {
        for x in 0..area.width {
            buffer[(area.x + x, area.y + y)] = whole[(x, y + scroll)].clone();
        }
    }
    let hint = Style::new().fg(theme.focus);
    let x = area.right().saturating_sub(8);
    if scroll > 0 {
        write(buffer, x, area.y, "↑ more", hint);
    }
    if scroll + area.height < height {
        write(buffer, x, area.bottom() - 1, "↓ more", hint);
    }
}

/// Links `from` to each of `to` through a horizontal trunk on row `trunk`. Works
/// both ways: one to many and many to one.
pub fn draw_tree(buffer: &mut Buffer, from: Point, trunk: u16, to: &[Point], style: Style) {
    let mut lines = Lines::default();
    if !to.is_empty() {
        lines.vertical(from.x, from.y, trunk, style);
    }
    for point in to {
        lines.horizontal(trunk, from.x, point.x, style);
        lines.vertical(point.x, trunk, point.y, style);
    }
    lines.draw(buffer);
}

/// Writes `text` from `(x, y)` on, cutting it at the edge of the buffer.
pub fn write(buffer: &mut Buffer, x: u16, y: u16, text: &str, style: Style) {
    let area = buffer.area;
    if x < area.right() && (area.top()..area.bottom()).contains(&y) {
        buffer.set_stringn(x, y, text, usize::from(area.right() - x), style);
    }
}

/// Width in cells.
#[must_use]
pub fn width(text: &str) -> u16 {
    Span::raw(text).width() as u16
}

/// `text` in at most `limit` cells, ending in `…` if it was cut.
#[must_use]
pub fn fit(text: &str, limit: u16) -> String {
    if width(text) <= limit {
        return text.to_owned();
    }
    let mut kept = String::new();
    for char in text.chars() {
        kept.push(char);
        if width(&kept) >= limit {
            kept.pop();
            break;
        }
    }
    if limit > 0 {
        kept.push('…');
    }
    kept
}

/// `text` in up to `lines` lines of `limit` cells. A line is broken after `_`, `-`, `.`, `/` or a
/// space, or before a capital letter; a word too long for a line is cut where it ends. The last
/// line ends in `…` if there is still more.
#[must_use]
pub fn wrap(text: &str, limit: u16, lines: usize) -> Vec<String> {
    let mut wrapped = Vec::new();
    let mut left = text;
    while wrapped.len() + 1 < lines && width(left) > limit {
        let mut fitting = 0;
        let mut broken = 0;
        let mut before = ' ';
        for (index, char) in left.char_indices() {
            let end = index + char.len_utf8();
            if char.is_uppercase() && before.is_lowercase() && index > 0 {
                broken = index;
            }
            if width(&left[..end]) > limit {
                break;
            }
            fitting = end;
            if matches!(char, '_' | '-' | '.' | '/' | ' ') {
                broken = end;
            }
            before = char;
        }
        // A break too close to the start would waste the line.
        let cut = if width(&left[..broken]) * 3 >= limit {
            broken
        } else {
            fitting
        };
        if cut == 0 {
            break;
        }
        wrapped.push(left[..cut].trim_end().to_owned());
        left = left[cut..].trim_start();
    }
    wrapped.push(fit(left, limit));
    wrapped
}

/// `text` in at most `limit` cells, starting with `…` if it was cut: the end of a path
/// is what tells one from another.
#[must_use]
pub fn fit_path(text: &str, limit: u16) -> String {
    if width(text) <= limit {
        return text.to_owned();
    }
    let mut start = text.len();
    for (index, _) in text.char_indices().rev() {
        if width(&text[index..]) >= limit {
            break;
        }
        start = index;
    }
    if limit == 0 {
        String::new()
    } else {
        format!("…{}", &text[start..])
    }
}

/// `text` centered in exactly `limit` cells.
fn centered(text: &str, limit: u16) -> String {
    let text = fit(text, limit);
    let free = usize::from(limit.saturating_sub(width(&text)));
    let left = free / 2;
    format!("{}{text}{}", " ".repeat(left), " ".repeat(free - left))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_by_cells_not_bytes() {
        assert_eq!(fit("ação", 4), "ação");
        assert_eq!(fit("coração", 5), "cora…");
        assert_eq!(fit("漢字漢字", 5), "漢字…");
        assert_eq!(fit("漢字漢字", 4), "漢…");
        assert_eq!(fit("abc", 0), "");
        assert_eq!(centered("abc", 6), " abc  ");
    }

    #[test]
    fn long_names_break_between_words() {
        assert_eq!(wrap("short.rs", 12, 2), ["short.rs"]);
        assert_eq!(wrap("commit_graph.rs", 12, 2), ["commit_", "graph.rs"]);
        assert_eq!(wrap("SymbolTargetKind", 12, 2), ["SymbolTarget", "Kind"]);
        assert_eq!(wrap("abcdefghij", 4, 2), ["abcd", "efg…"]);
        assert_eq!(wrap("commit_graph.rs", 12, 1), ["commit_grap…"]);
    }

    #[test]
    fn a_box_has_four_rows() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 9, 4));
        let area = buffer.area;
        draw_box(
            &mut buffer,
            area,
            &["checkout".into(), "▼ uses".into()],
            Color::Reset,
            Color::Reset,
        );
        let rows: Vec<String> = (0..4)
            .map(|y| (0..9).map(|x| buffer[(x, y)].symbol()).collect())
            .collect();
        assert_eq!(rows, ["╭───────╮", "│checko…│", "│▼ uses │", "╰───────╯"]);
    }

    #[test]
    fn lines_join_the_cards_they_arrive_at() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 5, 6));
        let card = Rect::new(0, 1, 5, 4);
        let color = Color::Reset;
        draw_box(&mut buffer, card, &[], color, color);
        let mut lines = Lines::default();
        lines.vertical(2, 0, 0, Style::new());
        lines.mark(3, 5, Stroke::UP.with(Stroke::LEFT), Style::new());
        // It passes by without arriving.
        lines.mark(1, 5, Stroke::LEFT.with(Stroke::RIGHT), Style::new());
        lines.join(&mut buffer, card);
        let row = |y| -> String { (0..5).map(|x| buffer[(x, y)].symbol()).collect() };
        assert_eq!((row(1), row(4)), ("╭─┴─╮".into(), "╰──┬╯".into()));
    }

    #[test]
    fn a_stretch_of_two_colors_is_neutral() {
        let [red, blue] = [Color::Red, Color::Blue].map(|color| Style::new().fg(color));
        let mut lines = Lines::new(&theme::NEON);
        lines.horizontal(0, 0, 4, red);
        lines.horizontal(0, 3, 8, blue);
        let style = |x| lines.cells[&Point { x, y: 0 }].1;
        assert_eq!(
            [style(2), style(3), style(4)],
            [red, lines.shared, lines.shared]
        );
        assert_eq!(style(5), blue);
    }

    #[test]
    fn paths_lose_their_beginning() {
        assert_eq!(fit_path("src/a/b.ts", 10), "src/a/b.ts");
        assert_eq!(fit_path("src/a/b.ts", 7), "…a/b.ts");
        assert_eq!(fit_path("ação/ção", 4), "…ção");
        assert_eq!(fit_path("abc", 0), "");
    }
}
