//! Neovim through its command line: `nvim --server <address>`. See `docs/integrations.md`.
//!
//! The explorer may be running in a terminal of that same Neovim: the file never takes the
//! window of a terminal, nor takes room from it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use telescope_rs_core::model::Location;

use crate::EditorError;

pub use find::find;

mod find;

/// The window of files: the one in use, the one before, or any other. Lua.
const WINDOW: &str = include_str!("neovim/window.lua");
/// Opens a file in it. Lua.
const OPEN: &str = include_str!("neovim/open.lua");
/// Says where its cursor is. Lua.
const CURSOR: &str = include_str!("neovim/cursor.lua");

/// The language server that Neovim runs. Lua.
const SERVERS: &str = include_str!("neovim/servers.lua");
/// Sends it a request. Lua.
const REQUEST: &str = include_str!("neovim/request.lua");
/// Takes the answer, if it is here. Lua.
const ANSWER: &str = include_str!("neovim/answer.lua");

/// How long the server of the editor has to answer.
const TIMEOUT: Duration = Duration::from_secs(30);
/// How often the answer is looked for.
const PAUSE: Duration = Duration::from_millis(30);

/// Whether it is on the project. Lua.
const HOLDS: &str = include_str!("neovim/holds.lua");

/// How much of the project at `root` this Neovim is on: 2 with a file of it open, 1 only in one
/// of its folders, 0 neither.
fn holds(address: &Path, root: &Path) -> Result<u8, EditorError> {
    let answer = ask(
        address,
        HOLDS,
        &format!("[{}]", quoted(&root.to_string_lossy())),
    )?;
    Ok(answer.trim().parse().unwrap_or(0))
}

/// Position encoding of the language server that Neovim already runs for the file. `None` if it
/// runs none.
///
/// # Errors
///
/// [`EditorError::Failed`] if Neovim does not answer.
pub fn server(address: &Path, path: &Path) -> Result<Option<String>, EditorError> {
    let found = start(address, path, "", "")?;
    Ok(found.and_then(|found| found["encoding"].as_str().map(str::to_owned)))
}

/// Asks that server, and waits for the result. The editor is not held while the server works.
///
/// # Errors
///
/// [`EditorError::Failed`] if there is no server, it refuses or takes too long.
pub fn request(
    address: &Path,
    path: &Path,
    method: &str,
    params: &Value,
) -> Result<Value, EditorError> {
    let started = start(address, path, method, &params.to_string())?;
    let mut started = started.ok_or_else(|| failed("it has no server for this file".into()))?;
    let Some(id) = started["id"].as_u64() else {
        return Err(refused(&mut started));
    };
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        let answer = ask(address, ANSWER, &format!("[{id}]"))?;
        if answer.trim().is_empty() {
            thread::sleep(PAUSE);
            continue;
        }
        let mut answer = parsed(&answer)?;
        return match answer.get_mut("result") {
            Some(result) => Ok(result.take()),
            None => Err(refused(&mut answer)),
        };
    }
    Err(failed(format!("its server did not answer {method}")))
}

fn start(
    address: &Path,
    path: &Path,
    method: &str,
    params: &str,
) -> Result<Option<Value>, EditorError> {
    let arguments = format!(
        "[{}, {}, {}]",
        quoted(&path.to_string_lossy()),
        quoted(method),
        quoted(params)
    );
    let answer = parsed(&ask(address, &format!("{SERVERS}\n{REQUEST}"), &arguments)?)?;
    Ok((!answer.is_null()).then_some(answer))
}

fn parsed(answer: &str) -> Result<Value, EditorError> {
    serde_json::from_str(answer.trim()).map_err(|error| failed(error.to_string()))
}

/// The error in an answer.
fn refused(answer: &mut Value) -> EditorError {
    failed(answer["error"].as_str().unwrap_or("no answer").to_owned())
}

/// Opens the file and moves the cursor.
///
/// # Errors
///
/// [`EditorError::Failed`] if the server does not answer.
pub fn open(address: &Path, location: &Location) -> Result<(), EditorError> {
    let path = location.path.to_string_lossy();
    let arguments = format!(
        "[{}, {}, {}]",
        quoted(&path),
        location.line,
        location.column
    );
    ask(address, OPEN, &arguments).map(drop)
}

/// Current file, line and column.
///
/// # Errors
///
/// [`EditorError::Failed`] if the server does not answer.
pub fn cursor(address: &Path) -> Result<Option<Location>, EditorError> {
    let answer = ask(address, CURSOR, "[]")?;
    let place: Option<(PathBuf, u32, u32)> =
        serde_json::from_str(answer.trim()).map_err(|error| failed(error.to_string()))?;
    Ok(place.map(|(path, line, column)| Location { path, line, column }))
}

/// Runs a function of Lua in the server, after the one that finds the window.
fn ask(address: &Path, function: &str, arguments: &str) -> Result<String, EditorError> {
    let code = format!("(function(a)\n{WINDOW}\n{function}\nend)(_A)");
    let expression = format!("luaeval({}, {arguments})", quoted(&code));
    let output = telescope_rs_core::program::command("nvim")
        .arg("--server")
        .arg(address)
        .arg("--remote-expr")
        .arg(expression)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => EditorError::NotFound("nvim"),
            _ => EditorError::Io(error),
        })?;
    if !output.status.success() {
        // The first line says it; the others are where in Lua.
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(failed(message.lines().next().unwrap_or_default().into()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

const fn failed(message: String) -> EditorError {
    EditorError::Failed {
        program: "nvim",
        message,
    }
}

/// A string of Vim: nothing in it is special but the quote itself.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
