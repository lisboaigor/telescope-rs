//! Finds which of some words a text says. It looks at every word of a whole project, so it rules
//! most of them out without hashing them.

use std::collections::HashSet;

/// Words to look for.
pub(super) struct Words<'a> {
    all: HashSet<&'a str>,
    /// Whether one of them starts with this byte.
    starts: [bool; 256],
    /// Whether one of them has this many bytes; the last one is for the longer ones.
    lengths: [bool; 64],
}

impl<'a> Words<'a> {
    pub(super) fn new(words: impl Iterator<Item = &'a str>) -> Self {
        let all: HashSet<&str> = words.filter(|word| !word.is_empty()).collect();
        let (mut starts, mut lengths) = ([false; 256], [false; 64]);
        for word in &all {
            starts[usize::from(word.as_bytes()[0])] = true;
            lengths[word.len().min(63)] = true;
        }
        Self {
            all,
            starts,
            lengths,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The ones that `text` says, as whole words.
    pub(super) fn said_in<'t>(&self, text: &'t str) -> HashSet<&'t str> {
        let mut said = HashSet::new();
        if self.is_empty() {
            return said;
        }
        let mut add = |word: &'t str| {
            let Some(&first) = word.as_bytes().first() else {
                return;
            };
            if self.starts[usize::from(first)]
                && self.lengths[word.len().min(63)]
                && self.all.contains(word)
            {
                said.insert(word);
            }
        };
        // ASCII that is not of a word always ends one. The other letters are decoded only where
        // there is one.
        let ends =
            |letter: char| letter.is_ascii() && !letter.is_ascii_alphanumeric() && letter != '_';
        let bytes = text.as_bytes();
        let mut start = 0;
        for at in 0..=bytes.len() {
            if bytes.get(at).is_some_and(|&byte| !ends(char::from(byte))) {
                continue;
            }
            let word = &text[start..at];
            if word.is_ascii() {
                add(word);
            } else {
                word.split(|letter: char| !letter.is_alphanumeric() && letter != '_')
                    .for_each(&mut add);
            }
            start = at + 1;
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_words_are_found() {
        let words = Words::new(["Total", "ação", "id"].into_iter());
        let said = |text: &'static str| {
            let mut said: Vec<&str> = words.said_in(text).into_iter().collect();
            said.sort_unstable();
            said
        };
        assert_eq!(said("cart.Total(id)"), ["Total", "id"]);
        assert_eq!(said("SubTotal Total_ ids reação"), [""; 0]);
        assert_eq!(said("“ação”—Total…"), ["Total", "ação"]);
        assert_eq!(said("id"), ["id"]);
    }
}
