//! Moving the cursor through a text with the keys of Neovim: where each motion leads. Only the
//! text and the cursor matter here; the dialog around them is in [`crate::reader`].

/// Where the cursor is: line and character, both from 0.
pub type Place = (usize, usize);

/// A motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// A character to the left.
    Left,
    /// A character to the right.
    Right,
    /// A line up.
    Up,
    /// A line down.
    Down,
    /// Beginning of the line.
    LineStart,
    /// First character of the line that is not a space.
    FirstText,
    /// End of the line.
    LineEnd,
    /// Last character of the line that is not a space.
    LastText,
    /// The column of the count.
    Column,
    /// Beginning of the text of the next (`true`) or previous line.
    TextOfLine(bool),
    /// Beginning of the next word. `true`: only spaces separate words.
    Word(bool),
    /// Beginning of this word or of the previous one.
    WordBack(bool),
    /// End of this word or of the next one.
    WordEnd(bool),
    /// End of the previous word.
    WordEndBack(bool),
    /// Next (`true`) or previous empty line.
    Paragraph(bool),
    /// The other bracket of the pair or, with a count, that percentage of the file.
    Pair,
    /// First line, or the one of the count.
    FirstLine,
    /// Last line, or the one of the count.
    LastLine,
    /// A character of the line.
    Letter(Find),
}

/// A character to look for in the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Find {
    /// The character.
    pub letter: char,
    /// To the right.
    pub forward: bool,
    /// Stop right before it.
    pub till: bool,
}

impl Motion {
    /// Whether the cursor keeps the column it had, as far as each line allows.
    #[must_use]
    pub const fn keeps_column(self) -> bool {
        matches!(
            self,
            Self::Up | Self::Down | Self::FirstLine | Self::LastLine | Self::Paragraph(_)
        )
    }

    /// Whether it may go so far that the user will want to come back.
    #[must_use]
    pub const fn is_jump(self) -> bool {
        matches!(
            self,
            Self::FirstLine | Self::LastLine | Self::Paragraph(_) | Self::Pair
        )
    }
}

/// Where a motion leads. `None` if there is nothing there.
#[must_use]
pub fn go(lines: &[String], at: Place, motion: Motion, count: Option<usize>) -> Option<Place> {
    let (line, column) = at;
    let text = lines.get(line)?;
    let last = lines.len() - 1;
    let times = count.unwrap_or(1);
    let repeated = |step: fn(&[String], Place, bool) -> Option<Place>, big: bool| {
        // No text has so many words: the first one that leads nowhere ends it.
        let mut place = at;
        for _ in 0..times {
            match step(lines, place, big) {
                Some(next) if next != place => place = next,
                _ => break,
            }
        }
        (place != at).then_some(place)
    };
    let below = |by: usize| (line + by).min(last);
    Some(match motion {
        Motion::Left => (line, column.saturating_sub(times)),
        Motion::Right => (line, column.saturating_add(times).min(end(text))),
        Motion::Up => (line.saturating_sub(times), column),
        Motion::Down => (below(times), column),
        Motion::LineStart => (line, 0),
        Motion::FirstText => (line, first_text(text)),
        Motion::LineEnd => (below(times - 1), end(&lines[below(times - 1)])),
        Motion::LastText => {
            let line = below(times - 1);
            (line, end(lines[line].trim_end()))
        }
        Motion::Column => (line, (times - 1).min(end(text))),
        Motion::TextOfLine(true) => (below(times), first_text(&lines[below(times)])),
        Motion::TextOfLine(false) => {
            let line = line.saturating_sub(times);
            (line, first_text(&lines[line]))
        }
        Motion::Word(big) => repeated(next_word, big)?,
        Motion::WordBack(big) => repeated(word_start, big)?,
        Motion::WordEnd(big) => repeated(word_end, big)?,
        Motion::WordEndBack(big) => repeated(previous_end, big)?,
        Motion::Paragraph(forward) => repeated(paragraph, forward)?,
        Motion::Pair => match count {
            Some(percent) if percent > 100 => return None,
            Some(percent) => ((percent * lines.len()).div_ceil(100).max(1) - 1, column),
            None => pair(lines, at)?,
        },
        Motion::FirstLine => (count.map_or(0, |line| line - 1).min(last), column),
        Motion::LastLine => (count.map_or(last, |line| line - 1).min(last), column),
        Motion::Letter(find) => (line, letter(text, column, find, times)?),
    })
}

/// Last place the cursor can be at in a line.
#[must_use]
pub fn end(text: &str) -> usize {
    text.chars().count().saturating_sub(1)
}

/// First character that is not a space.
#[must_use]
pub fn first_text(text: &str) -> usize {
    let found = text.chars().position(|letter| !letter.is_whitespace());
    found.unwrap_or_else(|| end(text))
}

/// The word under the cursor, or the next one of the line, and where it starts.
#[must_use]
pub fn word_at(text: &str, column: usize) -> Option<(usize, String)> {
    let letters: Vec<char> = text.chars().collect();
    let inside = (column..letters.len()).find(|&index| is_word(letters[index]))?;
    let before = letters[..inside].iter().rev();
    let start = inside - before.take_while(|&&letter| is_word(letter)).count();
    let word = letters[start..]
        .iter()
        .take_while(|&&letter| is_word(letter));
    Some((start, word.collect()))
}

/// Whether the character is part of a name.
#[must_use]
pub fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// A line without characters counts as a word.
    Empty,
    Space,
    Word,
    Other,
}

fn class(lines: &[String], (line, column): Place, big: bool) -> Class {
    match lines[line].chars().nth(column) {
        None => Class::Empty,
        Some(letter) if letter.is_whitespace() => Class::Space,
        Some(letter) if big || is_word(letter) => Class::Word,
        Some(_) => Class::Other,
    }
}

/// The place right after or before.
fn step(lines: &[String], (line, column): Place, forward: bool) -> Option<Place> {
    if forward {
        if column < end(&lines[line]) {
            Some((line, column + 1))
        } else {
            (line + 1 < lines.len()).then_some((line + 1, 0))
        }
    } else if column > 0 {
        Some((line, column - 1))
    } else {
        let line = line.checked_sub(1)?;
        Some((line, end(&lines[line])))
    }
}

/// Goes on to the last place of the same word.
fn edge(lines: &[String], mut at: Place, big: bool, forward: bool) -> Place {
    let own = class(lines, at, big);
    while let Some(next) = step(lines, at, forward)
        && next.0 == at.0
        && class(lines, next, big) == own
    {
        at = next;
    }
    at
}

fn next_word(lines: &[String], at: Place, big: bool) -> Option<Place> {
    let leaving = edge(lines, at, big, true);
    let Some(mut next) = step(lines, leaving, true) else {
        // The last word: to its end.
        return Some(leaving);
    };
    while class(lines, next, big) == Class::Space {
        match step(lines, next, true) {
            Some(after) => next = after,
            None => break,
        }
    }
    Some(next)
}

fn word_end(lines: &[String], at: Place, big: bool) -> Option<Place> {
    let mut next = step(lines, at, true)?;
    while matches!(class(lines, next, big), Class::Space | Class::Empty) {
        match step(lines, next, true) {
            Some(after) => next = after,
            None => return Some(next),
        }
    }
    Some(edge(lines, next, big, true))
}

fn word_start(lines: &[String], at: Place, big: bool) -> Option<Place> {
    let mut next = step(lines, at, false)?;
    while class(lines, next, big) == Class::Space {
        match step(lines, next, false) {
            Some(before) => next = before,
            None => return Some(next),
        }
    }
    Some(edge(lines, next, big, false))
}

fn previous_end(lines: &[String], at: Place, big: bool) -> Option<Place> {
    let start = edge(lines, at, big, false);
    let Some(mut next) = step(lines, start, false) else {
        // The first word: to its beginning.
        return Some(start);
    };
    while class(lines, next, big) == Class::Space {
        match step(lines, next, false) {
            Some(before) => next = before,
            None => return Some(next),
        }
    }
    Some(next)
}

fn paragraph(lines: &[String], (line, column): Place, forward: bool) -> Option<Place> {
    let last = lines.len() - 1;
    let is_empty = |line: &usize| lines[*line].is_empty();
    let found = if forward {
        let text = (line..=last).find(|line| !is_empty(line));
        text.and_then(|text| (text..=last).find(is_empty))
            .unwrap_or(last)
    } else {
        let text = (0..=line).rev().find(|line| !is_empty(line));
        text.and_then(|text| (0..text).rev().find(is_empty))
            .unwrap_or(0)
    };
    Some((found, column))
}

const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

/// The bracket that closes or opens the one under the cursor or, without one there, the next
/// one of the line. It counts brackets, inside of texts too, as Neovim does.
fn pair(lines: &[String], (line, column): Place) -> Option<Place> {
    let letters = lines[line].chars().enumerate().skip(column);
    let (start, own, other, forward) = letters.into_iter().find_map(|(index, letter)| {
        PAIRS.into_iter().find_map(|(open, close)| match letter {
            _ if letter == open => Some((index, open, close, true)),
            _ if letter == close => Some((index, close, open, false)),
            _ => None,
        })
    })?;
    let mut depth = 0_usize;
    let mut check = |letter: char| {
        if letter == own {
            depth += 1;
        } else if letter == other {
            depth -= 1;
        }
        depth == 0
    };
    if forward {
        (line..lines.len()).find_map(|index| {
            let from = if index == line { start } else { 0 };
            let mut letters = lines[index].chars().enumerate().skip(from);
            let (column, _) = letters.find(|&(_, letter)| check(letter))?;
            Some((index, column))
        })
    } else {
        (0..=line).rev().find_map(|index| {
            let mut letters: Vec<_> = lines[index].chars().enumerate().collect();
            if index == line {
                letters.truncate(start + 1);
            }
            let mut letters = letters.into_iter().rev();
            let (column, _) = letters.find(|&(_, letter)| check(letter))?;
            Some((index, column))
        })
    }
}

fn letter(text: &str, column: usize, find: Find, times: usize) -> Option<usize> {
    let places = text.chars().enumerate();
    let places = places.filter(|&(_, letter)| letter == find.letter);
    let mut places: Vec<usize> = places.map(|(index, _)| index).collect();
    // Right before one of them, stopping before it again would go nowhere.
    let skipped = usize::from(find.till);
    if find.forward {
        places.retain(|&index| index > column + skipped);
        places.get(times - 1).map(|index| index - skipped)
    } else {
        places.retain(|&index| index + skipped < column);
        places
            .iter()
            .rev()
            .nth(times - 1)
            .map(|index| index + skipped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    /// Every place a motion goes through when it is repeated.
    fn walk(lines: &[String], from: Place, motion: Motion) -> Vec<Place> {
        let next = |&at: &Place| go(lines, at, motion, None).filter(|&next| next != at);
        std::iter::successors(Some(from), next).skip(1).collect()
    }

    #[test]
    fn words_as_in_neovim() {
        // The places are those of NVIM with the same text.
        let text = lines("fn a_b(x: &str) {\n\n  é.go();\n}");
        assert_eq!(
            walk(&text, (0, 0), Motion::Word(false)),
            [
                (0, 3),
                (0, 6),
                (0, 7),
                (0, 8),
                (0, 10),
                (0, 11),
                (0, 14),
                (0, 16),
                (1, 0),
                (2, 2),
                (2, 3),
                (2, 4),
                (2, 6),
                (3, 0)
            ]
        );
        assert_eq!(
            walk(&text, (0, 0), Motion::Word(true)),
            [(0, 3), (0, 10), (0, 16), (1, 0), (2, 2), (3, 0)]
        );
        assert_eq!(
            walk(&text, (3, 0), Motion::WordBack(true)),
            [(2, 2), (1, 0), (0, 16), (0, 10), (0, 3), (0, 0)]
        );
        assert_eq!(
            walk(&text, (0, 0), Motion::WordEnd(true)),
            [(0, 1), (0, 8), (0, 14), (0, 16), (2, 8), (3, 0)]
        );
        assert_eq!(
            walk(&text, (3, 0), Motion::WordEndBack(true)),
            [(2, 8), (1, 0), (0, 16), (0, 14), (0, 8), (0, 1), (0, 0)]
        );
        let third = go(&text, (0, 0), Motion::Word(false), Some(3));
        assert_eq!(third, Some((0, 7)));
    }

    #[test]
    fn letters_of_the_line() {
        let text = lines("a, b, c, d");
        let find = |forward, till| {
            Motion::Letter(Find {
                letter: ',',
                forward,
                till,
            })
        };
        assert_eq!(
            walk(&text, (0, 0), find(true, false)),
            [(0, 1), (0, 4), (0, 7)]
        );
        assert_eq!(walk(&text, (0, 2), find(true, true)), [(0, 3), (0, 6)]);
        assert_eq!(
            walk(&text, (0, 9), find(false, true)),
            [(0, 8), (0, 5), (0, 2)]
        );
        assert_eq!(go(&text, (0, 0), find(true, false), Some(3)), Some((0, 7)));
        assert_eq!(go(&text, (0, 0), find(true, false), Some(4)), None);
    }

    #[test]
    fn pairs_and_paragraphs() {
        let text = lines("if (a[0]) {\n  b();\n\n}\n\nend");
        let pair = |at| go(&text, at, Motion::Pair, None);
        assert_eq!(pair((0, 0)), Some((0, 8)));
        assert_eq!(pair((0, 8)), Some((0, 3)));
        assert_eq!(pair((0, 9)), Some((3, 0)));
        assert_eq!(pair((3, 0)), Some((0, 10)));
        assert_eq!(pair((5, 0)), None);
        assert_eq!(go(&text, (0, 0), Motion::Pair, Some(50)), Some((2, 0)));
        let down = walk(&text, (0, 0), Motion::Paragraph(true));
        assert_eq!(down, [(2, 0), (4, 0), (5, 0)]);
        let up = walk(&text, (5, 0), Motion::Paragraph(false));
        assert_eq!(up, [(4, 0), (2, 0), (0, 0)]);
    }

    #[test]
    fn nothing_breaks_on_any_text() {
        let motions = [
            Motion::Left,
            Motion::Right,
            Motion::Up,
            Motion::Down,
            Motion::LineStart,
            Motion::FirstText,
            Motion::LineEnd,
            Motion::LastText,
            Motion::Column,
            Motion::TextOfLine(true),
            Motion::TextOfLine(false),
            Motion::Word(false),
            Motion::WordBack(false),
            Motion::WordEnd(false),
            Motion::WordEndBack(false),
            Motion::Paragraph(true),
            Motion::Paragraph(false),
            Motion::Pair,
            Motion::FirstLine,
            Motion::LastLine,
        ];
        for text in ["", "\n", "   ", "\n\n  \n", "a", "((\n]", "é\t日本 x\n\n"] {
            let text = lines(text);
            for motion in motions {
                for count in [None, Some(1), Some(7), Some(99_999)] {
                    for line in 0..text.len() {
                        for column in 0..=end(&text[line]) {
                            let place = go(&text, (line, column), motion, count);
                            assert!(place.is_none_or(|(line, _)| line < text.len()));
                        }
                    }
                }
            }
        }
        assert_eq!(go(&[], (0, 0), Motion::Down, None), None);
    }

    #[test]
    fn the_word_under_the_cursor() {
        assert_eq!(word_at("let a_b = 1;", 5), Some((4, "a_b".into())));
        assert_eq!(word_at("  run()", 0), Some((2, "run".into())));
        assert_eq!(word_at("run();", 4), None);
    }
}
