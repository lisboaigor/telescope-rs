//! VS Code through the `code` program. It only opens files: it does not report the
//! cursor.

use std::io::ErrorKind;
use std::process::Stdio;

use telescope_rs_core::model::Location;

use crate::EditorError;

/// Runs `code --reuse-window --goto <file>:<line>:<column>`.
///
/// # Errors
///
/// [`EditorError::NotFound`] without `code` in the `PATH`.
pub fn open(location: &Location) -> Result<(), EditorError> {
    let mut target = location.path.clone().into_os_string();
    let line = std::fs::read_to_string(&location.path)
        .ok()
        .and_then(|text| {
            let line = location.line.checked_sub(1)?;
            text.lines().nth(line as usize).map(str::to_owned)
        });
    let column = line.map_or(location.column, |line| {
        in_characters(&line, location.column)
    });
    target.push(format!(":{}:{column}", location.line));
    let output = telescope_rs_core::program::command("code")
        .arg("--reuse-window")
        .arg("--goto")
        .arg(target)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => EditorError::NotFound("code"),
            _ => EditorError::Io(error),
        })?;
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr);
    Err(EditorError::Failed {
        program: "code",
        message: message.lines().next().unwrap_or_default().into(),
    })
}

/// VS Code counts characters, and we count bytes. Both from 1.
fn in_characters(line: &str, column: u32) -> u32 {
    let before = column.saturating_sub(1) as usize;
    let characters = line.char_indices().take_while(|(at, _)| *at < before);
    u32::try_from(characters.count()).map_or(column, |count| count + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_counted_in_characters() {
        let line = "ação = 1";
        // Two of its letters take two bytes each.
        assert_eq!(in_characters(line, 1), 1);
        assert_eq!(in_characters(line, 8), 6);
        assert_eq!(in_characters("", 1), 1);
    }
}
