//! Requests and responses over the server process.
//!
//! A thread reads the server output. It answers the requests the **server** makes
//! (`workspace/configuration`, `client/registerCapability`,
//! `window/workDoneProgress/create`): without an answer, some servers hang.

use std::collections::HashSet;
use std::io::{BufReader, ErrorKind};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use lsp_types::notification::{Exit, Notification};
use lsp_types::request::{Request, Shutdown};
use serde_json::{Value, json};

use super::{LspError, transport};
use crate::model::LspStatus;

/// How long a server has to end by itself.
const EXIT_TIMEOUT: Duration = Duration::from_secs(2);

/// Connection to a server. Dropping it ends the process.
#[derive(Debug)]
pub struct Client {
    process: Child,
    input: Arc<Mutex<ChildStdin>>,
    responses: Receiver<Value>,
    last_id: i64,
}

/// Starts the program in `root`. `on_status` hears, from another thread, whether the
/// server is still reading the project.
///
/// # Errors
///
/// [`LspError::ServerNotFound`] or [`LspError::Io`].
pub fn spawn(
    command: &[String],
    root: &Path,
    on_status: impl Fn(LspStatus) + Send + 'static,
) -> Result<Client, LspError> {
    let Some((program, arguments)) = command.split_first() else {
        return Err(LspError::ServerNotFound(String::new()));
    };
    let mut process = crate::program::command(program)
        .args(arguments)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => LspError::ServerNotFound(program.to_owned()),
            _ => LspError::Io(error),
        })?;
    let (Some(input), Some(output)) = (process.stdin.take(), process.stdout.take()) else {
        return Err(LspError::ServerExited);
    };
    let input = Arc::new(Mutex::new(input));
    let (sender, responses) = mpsc::channel();
    let replies = Arc::clone(&input);
    thread::Builder::new()
        .name("lsp-reader".into())
        .spawn(move || read_messages(output, &replies, &sender, on_status))?;
    Ok(Client {
        process,
        input,
        responses,
        last_id: 0,
    })
}

/// Sends a request and waits for the response with the same id.
///
/// # Errors
///
/// [`LspError::Timeout`], [`LspError::ServerExited`] or [`LspError::Rejected`].
pub fn request<R: Request>(
    client: &mut Client,
    params: R::Params,
    timeout: Duration,
) -> Result<R::Result, LspError> {
    client.last_id += 1;
    let id = client.last_id;
    let message = json!({ "jsonrpc": "2.0", "id": id, "method": R::METHOD, "params": params });
    send(&client.input, &message)?;

    let deadline = Instant::now() + timeout;
    let mut response = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match client.responses.recv_timeout(left) {
            // The answer to a request that already timed out has another id.
            Ok(response) if response["id"] == id => break response,
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return Err(LspError::Timeout(R::METHOD)),
            Err(RecvTimeoutError::Disconnected) => return Err(LspError::ServerExited),
        }
    };
    if let Some(error) = response.get("error") {
        return Err(LspError::Rejected {
            method: R::METHOD,
            message: error["message"].as_str().unwrap_or_default().to_owned(),
        });
    }
    Ok(serde_json::from_value(response["result"].take())?)
}

/// Sends a notification.
///
/// # Errors
///
/// [`LspError::Io`].
pub fn notify<N: Notification>(client: &mut Client, params: N::Params) -> Result<(), LspError> {
    let message = json!({ "jsonrpc": "2.0", "method": N::METHOD, "params": params });
    send(&client.input, &message)
}

impl Drop for Client {
    fn drop(&mut self) {
        // The process may already be gone; what matters is that it does not stay.
        let _ = request::<Shutdown>(self, (), EXIT_TIMEOUT);
        let _ = notify::<Exit>(self, ());
        let deadline = Instant::now() + EXIT_TIMEOUT;
        while Instant::now() < deadline {
            if !matches!(self.process.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn send(input: &Mutex<ChildStdin>, message: &Value) -> Result<(), LspError> {
    let mut input = input.lock().unwrap_or_else(PoisonError::into_inner);
    transport::write(&mut *input, message).map_err(|error| match error {
        LspError::Io(error) if error.kind() == ErrorKind::BrokenPipe => LspError::ServerExited,
        error => error,
    })
}

/// Runs until the server closes its output. Dropping `responses` tells whoever is
/// waiting.
fn read_messages(
    output: ChildStdout,
    input: &Mutex<ChildStdin>,
    responses: &Sender<Value>,
    on_status: impl Fn(LspStatus),
) {
    let mut output = BufReader::new(output);
    let mut activity = Activity::default();
    loop {
        let message = match transport::read(&mut output) {
            Ok(Some(message)) => message,
            Ok(None) => return,
            Err(LspError::Protocol(error)) => {
                tracing::warn!(%error, "invalid LSP message");
                continue;
            }
            Err(error) => {
                tracing::warn!(%error, "the LSP output ended");
                return;
            }
        };
        match (message["method"].as_str(), message.get("id")) {
            (Some(method), Some(id)) => {
                let reply = reply(id, method, &message["params"]);
                if send(input, &reply).is_err() {
                    return;
                }
            }
            (Some(method), None) => {
                if let Some(status) = activity.hear(method, &message["params"]) {
                    on_status(status);
                }
            }
            (None, _) => {
                if responses.send(message).is_err() {
                    return;
                }
            }
        }
    }
}

/// Answer to a request made by the server.
fn reply(id: &Value, method: &str, params: &Value) -> Value {
    let result = match method {
        // No settings: one `null` for each item asked about.
        "workspace/configuration" => {
            let count = params["items"].as_array().map_or(0, Vec::len);
            json!(vec![Value::Null; count])
        }
        "client/registerCapability"
        | "client/unregisterCapability"
        | "window/workDoneProgress/create" => Value::Null,
        _ => {
            let error = json!({ "code": -32601, "message": "method not found" });
            return json!({ "jsonrpc": "2.0", "id": id, "error": error });
        }
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Works out from the notifications whether the server is busy.
#[derive(Debug, Default)]
struct Activity {
    /// Work announced by `$/progress` that has not ended.
    running: HashSet<String>,
    /// rust-analyzer says it outright; then `$/progress` does not count.
    has_server_status: bool,
    last: Option<LspStatus>,
}

impl Activity {
    /// The new status, if the notification changed it.
    fn hear(&mut self, method: &str, params: &Value) -> Option<LspStatus> {
        let is_busy = match method {
            "experimental/serverStatus" => {
                self.has_server_status = true;
                !params["quiescent"].as_bool()?
            }
            "$/progress" if !self.has_server_status => {
                let token = params["token"].to_string();
                match params["value"]["kind"].as_str()? {
                    "begin" => self.running.insert(token),
                    "end" => self.running.remove(&token),
                    _ => return None,
                };
                !self.running.is_empty()
            }
            _ => return None,
        };
        let status = if is_busy {
            LspStatus::Indexing
        } else {
            LspStatus::Ready
        };
        (self.last.as_ref() != Some(&status)).then(|| self.last.insert(status).clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_requests_get_an_answer() {
        let params = json!({ "items": [{}, {}] });
        assert_eq!(
            reply(&json!(7), "workspace/configuration", &params)["result"],
            json!([null, null])
        );
        assert_eq!(
            reply(&json!("a"), "window/showDocument", &json!({}))["error"]["code"],
            -32601
        );
    }

    #[test]
    fn status_changes_only_when_the_work_does() {
        let progress =
            |token: &str, kind: &str| json!({ "token": token, "value": { "kind": kind } });
        let mut activity = Activity::default();
        let mut hear = |params: Value| activity.hear("$/progress", &params);
        assert_eq!(hear(progress("a", "begin")), Some(LspStatus::Indexing));
        assert_eq!(hear(progress("b", "begin")), None);
        assert_eq!(hear(progress("a", "report")), None);
        assert_eq!(hear(progress("a", "end")), None);
        assert_eq!(hear(progress("b", "end")), Some(LspStatus::Ready));
    }
}
