//! Translates LSP types into those of [`crate::model`], and back.

use std::path::{Path, PathBuf};

use lsp_types::{DocumentSymbol, DocumentSymbolResponse, Position, Uri};

use crate::model::{Location, Symbol, SymbolKind};

/// What the server counts in a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Bytes.
    Utf8,
    /// 16-bit units, the default of the protocol.
    Utf16,
}

/// Reduces the LSP classification to the project's.
#[must_use]
pub fn kind(kind: lsp_types::SymbolKind) -> SymbolKind {
    use lsp_types::SymbolKind as Lsp;
    match kind {
        Lsp::MODULE | Lsp::NAMESPACE | Lsp::PACKAGE => SymbolKind::Module,
        Lsp::STRUCT => SymbolKind::Struct,
        Lsp::CLASS => SymbolKind::Class,
        Lsp::ENUM => SymbolKind::Enum,
        Lsp::ENUM_MEMBER => SymbolKind::Variant,
        Lsp::INTERFACE => SymbolKind::Interface,
        Lsp::OBJECT => SymbolKind::Impl,
        Lsp::TYPE_PARAMETER => SymbolKind::TypeAlias,
        Lsp::FUNCTION => SymbolKind::Function,
        Lsp::METHOD | Lsp::CONSTRUCTOR => SymbolKind::Method,
        Lsp::FIELD | Lsp::PROPERTY => SymbolKind::Field,
        Lsp::CONSTANT | Lsp::VARIABLE => SymbolKind::Constant,
        _ => SymbolKind::Other,
    }
}

/// Flattens the answer to `documentSymbol` in pre-order. What is declared inside a
/// function or a constant is left out: it is detail, not structure.
#[must_use]
pub fn symbols(
    path: &Path,
    source: &str,
    response: &DocumentSymbolResponse,
    encoding: Encoding,
) -> Vec<Symbol> {
    let mut symbols = Vec::new();
    match response {
        DocumentSymbolResponse::Nested(tree) => {
            for symbol in tree {
                flatten(path, source, symbol, encoding, None, &mut symbols);
            }
        }
        // Servers without a hierarchy: everything is at the top.
        DocumentSymbolResponse::Flat(list) => {
            symbols.extend(list.iter().map(|symbol| Symbol {
                name: symbol.name.clone(),
                kind: kind(symbol.kind),
                parent: None,
                location: location(path, source, symbol.location.range.start, encoding),
            }));
        }
    }
    symbols
}

fn flatten(
    path: &Path,
    source: &str,
    symbol: &DocumentSymbol,
    encoding: Encoding,
    parent: Option<usize>,
    symbols: &mut Vec<Symbol>,
) {
    let owner = parent.map(|parent| symbols[parent].kind);
    let kind = match (kind(symbol.kind), owner) {
        // rust-analyzer calls `new() -> Self` a function.
        (
            SymbolKind::Function,
            Some(SymbolKind::Impl | SymbolKind::Interface | SymbolKind::Class),
        ) => SymbolKind::Method,
        (kind, _) => kind,
    };
    let index = symbols.len();
    symbols.push(Symbol {
        name: symbol.name.clone(),
        kind,
        parent,
        location: location(path, source, symbol.selection_range.start, encoding),
    });
    if matches!(
        kind,
        SymbolKind::Function | SymbolKind::Method | SymbolKind::Constant
    ) {
        return;
    }
    for child in symbol.children.iter().flatten() {
        flatten(path, source, child, encoding, Some(index), symbols);
    }
}

/// Converts a zero-based position to the [`Location`] convention. `source` is the
/// text of the file: without it there is no way to count bytes.
#[must_use]
pub fn location(path: &Path, source: &str, position: Position, encoding: Encoding) -> Location {
    let bytes = match encoding {
        Encoding::Utf8 => position.character,
        Encoding::Utf16 => {
            let line = line(source, position.line);
            let mut units = position.character;
            line.chars()
                .take_while(|char| {
                    let is_before = units > 0;
                    units = units.saturating_sub(char.len_utf16() as u32);
                    is_before
                })
                .map(|char| char.len_utf8() as u32)
                .sum()
        }
    };
    Location {
        path: path.to_path_buf(),
        line: position.line + 1,
        column: bytes + 1,
    }
}

/// The opposite of [`location`].
#[must_use]
pub fn position(source: &str, location: &Location, encoding: Encoding) -> Position {
    let line_index = location.line.saturating_sub(1);
    let bytes = location.column.saturating_sub(1);
    let character = match encoding {
        Encoding::Utf8 => bytes,
        Encoding::Utf16 => line(source, line_index)
            .char_indices()
            .take_while(|(index, _)| *index < bytes as usize)
            .map(|(_, char)| char.len_utf16() as u32)
            .sum(),
    };
    Position::new(line_index, character)
}

/// Text of a line, counted from 0. Empty if there is none.
#[must_use]
pub fn line(source: &str, index: u32) -> &str {
    source.lines().nth(index as usize).unwrap_or_default()
}

/// `file://` address of an absolute path. `None` only if it cannot be written as one.
#[must_use]
pub fn uri(path: &Path) -> Option<Uri> {
    let mut text = String::from("file://");
    let mut whole = path.to_str()?.to_owned();
    if cfg!(windows) {
        whole = whole.replace('\\', "/");
    }
    // A path of Windows starts by its drive: `file:///C:/code`.
    if has_drive(&whole) {
        text.push('/');
    }
    for byte in whole.bytes() {
        match byte {
            b':' if has_drive(&whole) => text.push(':'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                text.push(char::from(byte));
            }
            _ => text.push_str(&format!("%{byte:02X}")),
        }
    }
    text.parse().ok()
}

/// The opposite of [`uri`]. `None` if it is not a file.
#[must_use]
pub fn path(uri: &Uri) -> Option<PathBuf> {
    let text = uri.as_str().strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let digits = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            _ => byte,
        });
    }
    let text = String::from_utf8(bytes).ok()?;
    let drive = text.strip_prefix('/').filter(|rest| has_drive(rest));
    Some(PathBuf::from(drive.unwrap_or(&text)))
}

/// Whether it starts as `C:` does.
fn has_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_converted_to_bytes_and_back() {
        // `ç` and `ã` take 2 bytes and 1 unit; `🦀` takes 4 bytes and 2 units.
        let source = "x\nação 🦀 fim\n";
        for (encoding, character, column) in [
            (Encoding::Utf16, 0, 1),
            (Encoding::Utf16, 4, 7),
            (Encoding::Utf16, 8, 13),
            (Encoding::Utf8, 11, 12),
        ] {
            let position = Position::new(1, character);
            let converted = location(Path::new("/a"), source, position, encoding);
            assert_eq!((converted.line, converted.column), (2, column));
            assert_eq!(super::position(source, &converted, encoding), position);
        }
    }

    #[test]
    fn paths_survive_the_address() {
        let original = Path::new("/um projeto/ação #1/100%.rs");
        let address = uri(original).unwrap();
        assert_eq!(
            address.as_str(),
            "file:///um%20projeto/a%C3%A7%C3%A3o%20%231/100%25.rs"
        );
        assert_eq!(path(&address).as_deref(), Some(original));
        assert_eq!(path(&"untitled:x".parse().unwrap()), None);
    }

    #[test]
    fn a_drive_of_windows_is_part_of_the_address() {
        let address = uri(Path::new("C:/code/a.rs")).unwrap();
        assert_eq!(address.as_str(), "file:///C:/code/a.rs");
        // Some servers write the colon as any other sign.
        let answered = "file:///C%3A/code/a.rs".parse().unwrap();
        assert_eq!(path(&answered).as_deref(), Some(Path::new("C:/code/a.rs")));
    }
}
