//! Protocol framing: `Content-Length: N\r\n\r\n` and the JSON.

use std::io::{BufRead, Error, ErrorKind, Write};

use super::LspError;

/// Reads a message. `None` at the end of the input.
///
/// # Errors
///
/// [`LspError::Protocol`] or [`LspError::Io`].
pub fn read(input: &mut impl BufRead) -> Result<Option<serde_json::Value>, LspError> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            length = value.trim().parse().ok();
        }
    }
    let length = length.ok_or_else(|| Error::new(ErrorKind::InvalidData, "no Content-Length"))?;
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

/// Writes a message and flushes.
///
/// # Errors
///
/// [`LspError::Io`].
pub fn write(output: &mut impl Write, message: &serde_json::Value) -> Result<(), LspError> {
    let body = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_is_written_can_be_read() {
        let messages = [json!({ "name": "ação" }), json!([1, 2])];
        let mut wire = Vec::new();
        for message in &messages {
            write(&mut wire, message).unwrap();
        }
        let mut input = wire.as_slice();
        for message in messages {
            assert_eq!(read(&mut input).unwrap(), Some(message));
        }
        assert_eq!(read(&mut input).unwrap(), None);
    }

    #[test]
    fn broken_messages_are_errors() {
        for wire in [
            "X: 1\r\n\r\n{}",
            "Content-Length: 9\r\n\r\n{}",
            "Content-Length: 2\r\n\r\n{]",
        ] {
            assert!(read(&mut wire.as_bytes()).is_err(), "{wire:?}");
        }
    }
}
