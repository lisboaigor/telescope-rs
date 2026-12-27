//! What can be typed after `:`: the commands of Neovim that go somewhere, in the code dialog, and
//! those that close, everywhere.

/// A command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Go to a line: `42`, `$`, `+3`, `$-5`.
    Line(Base, i64),
    /// Open a file, by its path or the end of it.
    Open(String),
    /// Find a text, down (`true`) or up.
    Find(String, bool),
    /// Stop showing where the text to find is.
    Unmark,
    /// Close what is open or, with nothing open, the program.
    Quit,
    /// Close the program.
    QuitAll,
}

/// Where a line is counted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    /// The beginning of the file.
    Start,
    /// The cursor.
    Cursor,
    /// The last line.
    End,
}

/// Reads a command. `None` if it is not one of these.
#[must_use]
pub fn parse(text: &str) -> Option<Command> {
    let text = text.trim();
    if let Some(command) = line(text) {
        return Some(command);
    }
    for (mark, forward) in [('/', true), ('?', false)] {
        if let Some(found) = text.strip_prefix(mark) {
            return Some(Command::Find(found.to_owned(), forward));
        }
    }
    let (name, rest) = text.split_once(' ').unwrap_or((text, ""));
    let rest = rest.trim();
    match name {
        "e" | "ed" | "edit" | "fin" | "find" if !rest.is_empty() => {
            Some(Command::Open(rest.to_owned()))
        }
        "noh" | "nohl" | "nohlsearch" if rest.is_empty() => Some(Command::Unmark),
        "q" | "quit" | "q!" | "quit!" | "clo" | "close" if rest.is_empty() => Some(Command::Quit),
        "qa" | "qa!" | "qall" | "qall!" | "quita" | "quitall" if rest.is_empty() => {
            Some(Command::QuitAll)
        }
        _ => None,
    }
}

fn line(text: &str) -> Option<Command> {
    let is_digit = |letter: char| letter.is_ascii_digit();
    let (base, start, rest) = if let Some(rest) = text.strip_prefix('$') {
        (Base::End, 0, rest)
    } else if let Some(rest) = text.strip_prefix('.') {
        (Base::Cursor, 0, rest)
    } else {
        let rest = text.trim_start_matches(is_digit);
        match &text[..text.len() - rest.len()] {
            "" if rest.is_empty() => return None,
            "" => (Base::Cursor, 0, rest),
            digits => (Base::Start, digits.parse().ok()?, rest),
        }
    };
    let by = match rest {
        "" => 0,
        "+" => 1,
        "-" => -1,
        _ if !rest.starts_with(['+', '-']) || !rest[1..].chars().all(is_digit) => return None,
        _ => rest.parse::<i64>().ok()?,
    };
    Some(Command::Line(base, i64::checked_add(start, by)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_goes_somewhere() {
        for (text, expected) in [
            ("42", Command::Line(Base::Start, 42)),
            ("$", Command::Line(Base::End, 0)),
            ("$-5", Command::Line(Base::End, -5)),
            (".+2", Command::Line(Base::Cursor, 2)),
            ("+", Command::Line(Base::Cursor, 1)),
            ("-3", Command::Line(Base::Cursor, -3)),
            ("e src/app.rs", Command::Open("src/app.rs".into())),
            ("find app.rs", Command::Open("app.rs".into())),
            ("/two words", Command::Find("two words".into(), true)),
            ("?up", Command::Find("up".into(), false)),
            ("noh", Command::Unmark),
            ("q", Command::Quit),
            ("qa", Command::QuitAll),
        ] {
            assert_eq!(parse(text), Some(expected), "{text}");
        }
        for text in [
            "",
            "w",
            "wq",
            "e",
            "1,5d",
            "+a",
            "s/a/b/",
            "99999999999999999999",
            "42 d",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
