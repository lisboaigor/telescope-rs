//! Reads a file by the patterns of a [`Description`], without a grammar. It is approximate: it
//! knows where the comments, the strings and the blocks are, and not what the code means.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::ops::Range;

use super::outline::Declaration;
use super::{Token, TokenKind};
use crate::model::{Blocks, Description, SymbolKind};

/// A comment or a string, in bytes.
struct Piece {
    range: Range<usize>,
    kind: TokenKind,
}

/// What each piece of the text is, in reading order.
pub(crate) fn tokens(description: &Description, text: &str) -> Vec<Token> {
    let pieces = pieces(description, text);
    let keywords: HashSet<&str> = description
        .text
        .keywords
        .iter()
        .map(String::as_str)
        .collect();
    let mut found: Vec<Piece> = Vec::new();
    let mut from = 0;
    let end = Piece {
        range: text.len()..text.len(),
        kind: TokenKind::Comment,
    };
    for piece in pieces.into_iter().chain([end]) {
        let code = &text[from..piece.range.start];
        found.extend(words(code).filter_map(|word| {
            let after = code[word.end..].trim_start_matches(' ');
            Some(Piece {
                kind: kind_of(&code[word.clone()], after, &keywords)?,
                range: from + word.start..from + word.end,
            })
        }));
        from = piece.range.end;
        if !piece.range.is_empty() {
            found.push(piece);
        }
    }
    by_line(text, &found)
}

fn kind_of(word: &str, after: &str, keywords: &HashSet<&str>) -> Option<TokenKind> {
    let first = word.chars().next()?;
    if keywords.contains(word) {
        Some(TokenKind::Keyword)
    } else if first.is_ascii_digit() || matches!(word, "true" | "false" | "null" | "nil" | "None") {
        Some(TokenKind::Literal)
    } else if after.starts_with('(') {
        Some(TokenKind::Function)
    } else if first.is_uppercase() && word.chars().any(char::is_lowercase) {
        Some(TokenKind::Type)
    } else {
        None
    }
}

/// Words and numbers, in bytes.
fn words(text: &str) -> impl Iterator<Item = Range<usize>> {
    let is_word = |char: char| char.is_alphanumeric() || char == '_';
    let mut chars = text.char_indices().peekable();
    std::iter::from_fn(move || {
        let (start, _) = chars.by_ref().find(|&(_, char)| is_word(char))?;
        while chars.next_if(|&(_, char)| is_word(char)).is_some() {}
        let end = chars.peek().map_or(text.len(), |&(end, _)| end);
        Some(start..end)
    })
}

/// Splits what crosses lines.
fn by_line(text: &str, pieces: &[Piece]) -> Vec<Token> {
    let mut tokens = Vec::with_capacity(pieces.len());
    let mut lines = text.split_inclusive('\n').scan(0, |start, line| {
        let own = *start;
        *start += line.len();
        Some((own, line.trim_end_matches(['\n', '\r']).len(), line.len()))
    });
    let mut line = 0;
    let mut current = lines.next();
    for piece in pieces {
        while let Some((start, length, whole)) = current {
            if piece.range.start < start + whole {
                let from = piece.range.start.max(start) - start;
                let to = (piece.range.end - start).min(length);
                if from < to {
                    tokens.push(Token {
                        line,
                        start: from,
                        end: to,
                        kind: piece.kind,
                    });
                }
                if piece.range.end <= start + whole {
                    break;
                }
            }
            line += 1;
            current = lines.next();
        }
    }
    tokens
}

/// Comments and strings, in reading order.
fn pieces(description: &Description, text: &str) -> Vec<Piece> {
    let rules = &description.text;
    let starts: HashSet<u8> = (rules.line_comments.iter())
        .chain(rules.block_comments.iter().map(|(start, _)| start))
        .chain(&rules.strings)
        .filter_map(|mark| mark.bytes().next())
        .collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        // Every mark starts with ASCII, so that a mark never starts inside of a letter.
        if !starts.contains(&text.as_bytes()[at]) || !text.is_char_boundary(at) {
            at += 1;
            continue;
        }
        match piece_at(description, text, at) {
            Some(piece) => {
                at = piece.range.end.max(at + 1);
                found.push(piece);
            }
            None => at += 1,
        }
    }
    found
}

fn piece_at(description: &Description, text: &str, at: usize) -> Option<Piece> {
    let rules = &description.text;
    let rest = &text[at..];
    let line = rest.lines().next().unwrap_or_default();
    let piece = |length: usize, kind| Piece {
        range: at..at + length,
        kind,
    };
    let mut blocks = rules.block_comments.iter();
    if let Some((start, end)) = blocks.find(|(start, _)| rest.starts_with(start.as_str())) {
        let inside = &rest[start.len()..];
        let length = inside.find(end.as_str()).map(|length| length + end.len());
        let length = start.len() + length.unwrap_or(inside.len());
        return Some(piece(length, TokenKind::Comment));
    }
    let mut comments = rules.line_comments.iter();
    if comments.any(|start| rest.starts_with(start.as_str())) {
        return Some(piece(line.len(), TokenKind::Comment));
    }
    let mut strings: Vec<&String> = rules.strings.iter().collect();
    strings.sort_by_key(|mark| Reverse(mark.len()));
    let mark = strings
        .into_iter()
        .find(|mark| rest.starts_with(mark.as_str()))?;
    let is_long = mark.len() >= 3 || mark == "`";
    let inside = if is_long { rest } else { line };
    let length = string_length(inside, mark);
    if is_long {
        // The rest of a file that is cut.
        return Some(piece(length.unwrap_or(rest.len()), TokenKind::String));
    }
    // Without an end it is an apostrophe, or something else.
    Some(piece(length?, TokenKind::String))
}

/// Length of a string with its marks. `None` if it does not end.
fn string_length(text: &str, mark: &str) -> Option<usize> {
    let mut at = mark.len();
    while let Some(rest) = text.get(at..).filter(|rest| !rest.is_empty()) {
        if rest.starts_with(mark) {
            return Some(at + mark.len());
        }
        let mut chars = rest.chars();
        let first = chars.next()?;
        at += first.len_utf8();
        if first == '\\' {
            at += chars.next().map_or(0, char::len_utf8);
        }
    }
    None
}

/// The text with spaces in the place of the comments and, if asked, of the strings. Everything
/// else stays where it was.
fn blank(description: &Description, text: &str, also_strings: bool) -> String {
    let mut bytes = text.as_bytes().to_vec();
    for piece in pieces(description, text) {
        if piece.kind == TokenKind::Comment || also_strings {
            let inside = &mut bytes[piece.range];
            for byte in inside.iter_mut().filter(|byte| **byte != b'\n') {
                *byte = b' ';
            }
        }
    }
    // Whole pieces became spaces, so no letter was cut in half.
    String::from_utf8_lossy(&bytes).into_owned()
}

/// What the file declares, in reading order.
pub(crate) fn declarations(description: &Description, text: &str) -> Vec<Declaration> {
    let code = blank(description, text, true);
    declarations_in(description, &code)
}

/// A name that a pattern found.
struct Found<'a> {
    name: &'a str,
    kind: SymbolKind,
    start: usize,
    is_public: bool,
}

fn declarations_in(description: &Description, code: &str) -> Vec<Declaration> {
    let mut found: Vec<Found<'_>> = Vec::new();
    for rule in &description.declares {
        for captures in rule.pattern.regex().captures_iter(code) {
            let (Some(name), Some(whole)) = (captures.name("name"), captures.get(0)) else {
                continue;
            };
            let public = rule.public.as_ref();
            found.push(Found {
                name: name.as_str(),
                kind: rule.kind,
                start: name.start(),
                is_public: public.is_none_or(|public| public.regex().is_match(whole.as_str())),
            });
        }
    }
    // The order of the rules decides between two for the same name.
    found.sort_by_key(|found| found.start);
    found.dedup_by_key(|found| found.start);

    let breaks: Vec<usize> = code.match_indices('\n').map(|(at, _)| at).collect();
    let line_of = |at: usize| breaks.partition_point(|&other| other < at);
    let mut open: Vec<(usize, SymbolKind)> = Vec::new();
    let mut declared = Vec::new();
    for found in found {
        while open.last().is_some_and(|&(end, _)| end <= found.start) {
            open.pop();
        }
        let owner = open.last().map(|&(_, kind)| kind);
        // What is inside of a function is not structure.
        if owner.is_some_and(|owner| !holds_others(owner)) {
            continue;
        }
        let after = found.start + found.name.len();
        let end = match description.text.blocks {
            Blocks::Braces => end_by_braces(code, after),
            Blocks::Indent => end_by_indent(code, found.start),
        };
        let kind = match (found.kind, owner) {
            (SymbolKind::Function, Some(owner)) if owner != SymbolKind::Module => {
                SymbolKind::Method
            }
            (kind, _) => kind,
        };
        declared.push(Declaration {
            name: found.name.to_owned(),
            kind,
            depth: open.len(),
            line: number(line_of(found.start)),
            last_line: number(line_of(end.saturating_sub(1).max(found.start))),
            is_public: found.is_public,
        });
        open.push((end, kind));
    }
    declared
}

const fn holds_others(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Module
            | SymbolKind::Struct
            | SymbolKind::Class
            | SymbolKind::Enum
            | SymbolKind::Interface
            | SymbolKind::Impl
    )
}

fn number(line: usize) -> u32 {
    u32::try_from(line + 1).unwrap_or(u32::MAX)
}

/// How a line goes on with the declaration of the one before.
const GOES_ON: [&str; 10] = [
    "{",
    ")",
    ",",
    ":",
    "->",
    "=>",
    "where",
    "extends",
    "implements",
    "throws",
];

/// Byte after the end of what is declared before `from`: its `}`, or its line without a block.
fn end_by_braces(code: &str, from: usize) -> usize {
    let mut parentheses = 0_i32;
    let mut braces = 0_i32;
    for (at, char) in code[from..].char_indices() {
        let at = from + at;
        match char {
            '(' | '[' => parentheses += 1,
            ')' | ']' => parentheses -= 1,
            '{' => braces += 1,
            '}' => {
                braces -= 1;
                if braces <= 0 {
                    // The end of who is around it, if this one has no block.
                    return if braces < 0 { at } else { at + 1 };
                }
            }
            ';' if braces == 0 && parentheses <= 0 => return at + 1,
            '\n' if braces == 0 && parentheses <= 0 => {
                let next = code[at..].trim_start();
                let is_open = code[from..at]
                    .trim_end()
                    .ends_with([',', ':', '=', '&', '|']);
                if !is_open && !GOES_ON.iter().any(|start| next.starts_with(start)) {
                    return at;
                }
            }
            _ => {}
        }
    }
    code.len()
}

/// Byte after the last line that is more indented than the one of `start`, with its `end`.
pub(crate) fn end_by_indent(code: &str, start: usize) -> usize {
    let line_start = code[..start].rfind('\n').map_or(0, |at| at + 1);
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut lines = code[line_start..].split_inclusive('\n');
    let first = lines.next().unwrap_or_default();
    let own = indent(first);
    let mut at = line_start + first.len();
    let mut end = at;
    for line in lines {
        at += line.len();
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        if indent(line) <= own {
            if text.starts_with([')', ']']) {
                // The end of a long list of parameters.
                end = at;
                continue;
            }
            let is_end = indent(line) == own && (text.starts_with("end") || text.starts_with('}'));
            return if is_end { at } else { end };
        }
        end = at;
    }
    end
}

/// Everything about a file that says who it uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Uses {
    /// Imports: the position of the rule, the path and the names.
    pub imports: Vec<(usize, String, Vec<String>)>,
    /// Names the others can use without saying which file they are in.
    pub declares: Vec<String>,
    /// Package it says it is in.
    pub package: Option<String>,
    /// Words of the code that are not after a dot.
    pub words: HashSet<String>,
    /// Words after a dot.
    pub members: HashSet<String>,
}

/// Finds who a file uses.
pub(crate) fn uses(description: &Description, text: &str) -> Uses {
    let with_strings = blank(description, text, false);
    let mut imports = Vec::new();
    for (index, rule) in description.imports.iter().enumerate() {
        let bodies: Vec<&str> = match &rule.inside {
            Some(inside) => {
                let bodies = inside.regex().captures_iter(&with_strings);
                bodies
                    .filter_map(|found| Some(found.name("body")?.as_str()))
                    .collect()
            }
            None => vec![&with_strings],
        };
        for body in bodies {
            imports.extend(
                rule.pattern
                    .regex()
                    .captures_iter(body)
                    .filter_map(|found| {
                        let path = found.name("path")?.as_str().trim().to_owned();
                        let names = found.name("names").map_or("", |names| names.as_str());
                        Some((index, path, split_names(names)))
                    }),
            );
        }
    }
    let Some(package) = &description.package else {
        return Uses {
            imports,
            ..Uses::default()
        };
    };
    let code = blank(description, text, true);
    let pattern = package.pattern.as_ref();
    let mut words = HashSet::new();
    let mut members = HashSet::new();
    for range in self::words(&code) {
        let word = &code[range.clone()];
        if word.starts_with(|first: char| first.is_ascii_digit()) {
            continue;
        }
        let is_member = code[..range.start].ends_with(['.', '>']);
        let kept = if is_member { &mut members } else { &mut words };
        if !kept.contains(word) {
            kept.insert(word.to_owned());
        }
    }
    Uses {
        imports,
        declares: shared(&declarations_in(description, &code), package.shares_all),
        package: pattern.and_then(|pattern| Some(pattern.find(&code, "name")?.to_owned())),
        words,
        members,
    }
}

/// `(a, b as c)` is `a` and `b`.
fn split_names(text: &str) -> Vec<String> {
    let names = text.split([',', '\n']);
    let names = names.filter_map(|name| {
        let name = name.trim_matches(|char: char| char.is_whitespace() || "(){}".contains(char));
        name.split_whitespace().next()
    });
    names.map(str::to_owned).collect()
}

/// Names at the top of the file, or of a namespace.
fn shared(declared: &[Declaration], all: bool) -> Vec<String> {
    let mut modules = 0;
    let mut names = Vec::new();
    for item in declared {
        modules = modules.min(item.depth);
        if item.depth > modules {
            continue;
        }
        match item.kind {
            SymbolKind::Module => modules = item.depth + 1,
            SymbolKind::Impl | SymbolKind::Method => {}
            // Where the program starts: nobody uses it by its name.
            SymbolKind::Function if item.name == "main" => {}
            SymbolKind::Function | SymbolKind::Constant if !all => {}
            _ => names.push(item.name.clone()),
        }
    }
    names
}
