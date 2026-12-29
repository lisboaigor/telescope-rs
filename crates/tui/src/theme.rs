//! Colors, by what they mean. Whoever draws asks the [`Theme`] of the screen for a color and
//! never names one. Where themes come from is in [`file`].

use ratatui::buffer::Buffer;
use ratatui::style::Color;

pub mod family;
pub mod file;

/// The color of everything on the screen. The keys of a theme file are these names, with `-`
/// in the place of `_`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Ordinary text.
    pub text: Color,
    /// Secondary text.
    pub dim: Color,
    /// Secondary text over the color of a card.
    pub soft: Color,
    /// Edges at rest.
    pub faint: Color,
    /// Focus and titles.
    pub focus: Color,
    /// `▼` what it uses, imports or calls. Also classes and structs, and what changed.
    pub outgoing: Color,
    /// `▲` who uses, imports or calls it. Also functions.
    pub incoming: Color,
    /// Cycles and failures. Also what was removed.
    pub cycle: Color,
    /// Active connection. Also interfaces, traits and types, and what was added.
    pub ok: Color,
    /// Deepest plane. Also the text over a solid color.
    pub background: Color,
    /// The same plane at the bottom of the screen.
    pub horizon: Color,
    /// Dots of the grid on the deepest plane.
    pub grid: Color,
    /// Covers everything behind the search and the dialogs.
    pub veil: Color,
    /// Card.
    pub card: Color,
    /// Focused card, or focused row of a list.
    pub card_focus: Color,
    /// Window.
    pub window: Color,
    /// Hottest card of the heat map.
    pub hottest: Color,
    /// Keywords in the code.
    pub keyword: Color,
    /// Comments in the code.
    pub comment: Color,
    /// Strings in the code.
    pub string: Color,
    /// Numbers and other literals in the code.
    pub literal: Color,
    /// Types in the code.
    pub type_name: Color,
    /// Functions in the code.
    pub function: Color,
}

/// Name of [`NEON`].
pub const DEFAULT: &str = "neon";

/// The approved look: neon over deep space. Also what a theme file does not say.
pub const NEON: Theme = Theme {
    text: Color::Rgb(0xd6, 0xe2, 0xf5),
    dim: Color::Rgb(0x74, 0x86, 0xa8),
    soft: Color::Rgb(0xa4, 0xb4, 0xd0),
    faint: Color::Rgb(0x2f, 0x40, 0x5e),
    focus: Color::Rgb(0x2a, 0xe0, 0xf5),
    outgoing: Color::Rgb(0xff, 0xc8, 0x57),
    incoming: Color::Rgb(0xd9, 0x8a, 0xff),
    cycle: Color::Rgb(0xff, 0x5d, 0x73),
    ok: Color::Rgb(0x5d, 0xf2, 0xb0),
    background: Color::Rgb(0x08, 0x0b, 0x14),
    horizon: Color::Rgb(0x0e, 0x14, 0x24),
    grid: Color::Rgb(0x1a, 0x23, 0x36),
    veil: Color::Rgb(0x02, 0x03, 0x07),
    card: Color::Rgb(0x1a, 0x25, 0x3c),
    card_focus: Color::Rgb(0x0f, 0x6b, 0x84),
    window: Color::Rgb(0x0d, 0x13, 0x21),
    hottest: Color::Rgb(0xff, 0x7a, 0x3d),
    keyword: Color::Rgb(0xd9, 0x8a, 0xff),
    comment: Color::Rgb(0x74, 0x86, 0xa8),
    string: Color::Rgb(0x5d, 0xf2, 0xb0),
    literal: Color::Rgb(0xff, 0x5d, 0x73),
    type_name: Color::Rgb(0xff, 0xc8, 0x57),
    function: Color::Rgb(0x2a, 0xe0, 0xf5),
};

/// [`NEON`] among 256 colors, chosen by eye, in the order of [`Theme::colors`].
const NEON_REDUCED: [u8; 17] = [
    254, 103, 146, 60, 51, 221, 177, 203, 85, 16, 16, 235, 16, 235, 23, 234, 208,
];

impl Default for Theme {
    fn default() -> Self {
        NEON
    }
}

/// How strong the color of a link is on the card.
const TINT: f64 = 0.2;

impl Theme {
    /// The background is light: the colors are for a lit screen.
    #[must_use]
    pub fn is_light(&self) -> bool {
        let Color::Rgb(red, green, blue) = self.background else {
            return false;
        };
        // How light each one looks, out of 10 000.
        let light = 2126 * u32::from(red) + 7152 * u32::from(green) + 722 * u32::from(blue);
        light > 128 * 10_000
    }

    /// Color of a card on the heat map, by the share of `changes` in the most active one.
    #[must_use]
    pub fn heat(&self, changes: u32, hottest: u32) -> Color {
        let share = f64::from(changes) / f64::from(hottest.max(1));
        blend(self.dim, self.hottest, share)
    }

    /// Border of a window, from left to right. With few colors, a single one.
    #[must_use]
    pub const fn accents(&self, few_colors: bool) -> [Color; 2] {
        if few_colors {
            [self.focus, self.focus]
        } else {
            [self.focus, self.incoming]
        }
    }

    /// The color of someone, the same wherever their name is. Not the ones of added and removed.
    #[must_use]
    pub fn person(&self, name: &str) -> Color {
        let colors = [
            self.incoming,
            self.keyword,
            self.type_name,
            self.outgoing,
            self.focus,
        ];
        let sum = name.bytes().fold(0_usize, |sum, byte| {
            sum.wrapping_mul(31).wrapping_add(usize::from(byte))
        });
        colors[sum % colors.len()]
    }

    /// Background of a whole line of this color in a window: added, removed or changed.
    #[must_use]
    pub fn band(&self, color: Color, is_focused: bool) -> Color {
        let share = if is_focused { 0.34 } else { 0.18 };
        blend(self.window, color, share)
    }

    /// Surface of a card linked to the focus by a line of this color.
    #[must_use]
    pub fn tinted(&self, color: Color) -> Color {
        blend(self.card, color, TINT)
    }

    /// Every color: first those of the interface, then those of the code.
    const fn colors(&self) -> [Color; 23] {
        [
            self.text,
            self.dim,
            self.soft,
            self.faint,
            self.focus,
            self.outgoing,
            self.incoming,
            self.cycle,
            self.ok,
            self.background,
            self.horizon,
            self.grid,
            self.veil,
            self.card,
            self.card_focus,
            self.window,
            self.hottest,
            self.keyword,
            self.comment,
            self.string,
            self.literal,
            self.type_name,
            self.function,
        ]
    }

    /// Replaces every 24-bit color by one of the 256. What is between two colors of the theme
    /// becomes the closest of them, so that surfaces are solid.
    pub fn reduce(&self, buffer: &mut Buffer) {
        let colors = self.colors();
        let mut table = colors.map(|color| (color, among_256(color)));
        if *self == NEON {
            for (entry, index) in table.iter_mut().zip(NEON_REDUCED) {
                entry.1 = Color::Indexed(index);
            }
        }
        let closest = |color: Color| {
            let found = table.iter().min_by_key(|(own, _)| distance(*own, color));
            match (color, found) {
                (Color::Rgb(..), Some((_, reduced))) => *reduced,
                _ => color,
            }
        };
        // Cells side by side have mostly the same colors.
        let mut last = [(Color::Reset, Color::Reset); 2];
        for cell in &mut buffer.content {
            for (color, last) in [&mut cell.fg, &mut cell.bg].into_iter().zip(&mut last) {
                if last.0 != *color {
                    *last = (*color, closest(*color));
                }
                *color = last.1;
            }
        }
    }
}

/// Color between `from` and `to`, with `share` from 0 to 1.
#[must_use]
pub fn blend(from: Color, to: Color, share: f64) -> Color {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (from, to) else {
        return from;
    };
    let mix = |from: u8, to: u8| {
        let (from, to) = (f64::from(from), f64::from(to));
        (from + (to - from) * share.clamp(0.0, 1.0)).round() as u8
    };
    Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
}

/// How different two 24-bit colors are.
fn distance(one: Color, other: Color) -> u32 {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (one, other) else {
        return u32::MAX;
    };
    [(r1, r2), (g1, g2), (b1, b2)]
        .into_iter()
        .map(|(one, other)| u32::from(one.abs_diff(other)).pow(2))
        .sum()
}

/// The closest of the 240 colors every 256-color terminal has in the same place: a cube of 6
/// levels and 24 grays. The first 16 are those of the user, and may be anything.
#[must_use]
pub fn among_256(color: Color) -> Color {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let level = |step: u8| LEVELS[usize::from(step)];
    let known = |index: u8| match index {
        232.. => {
            let gray = 8 + 10 * (index - 232);
            Color::Rgb(gray, gray, gray)
        }
        _ => {
            let place = index - 16;
            Color::Rgb(level(place / 36), level(place / 6 % 6), level(place % 6))
        }
    };
    let closest = (16..=255).min_by_key(|&index| distance(known(index), color));
    closest.map_or(color, Color::Indexed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_256_colors_are_where_terminals_have_them() {
        for (color, index) in [
            (Color::Rgb(0, 0, 0), 16),
            (Color::Rgb(0xff, 0xff, 0xff), 231),
            (Color::Rgb(0x5f, 0x87, 0xaf), 67),
            (Color::Rgb(0x80, 0x80, 0x80), 244),
        ] {
            assert_eq!(among_256(color), Color::Indexed(index));
        }
    }
}
