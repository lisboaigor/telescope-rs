//! The entry point for UIs.
//!
//! The slow work runs in another thread. The UI asks through a method, which
//! returns immediately, and receives the result as an [`Event`]. Events are
//! serializable: a UI in another process can receive them as JSON.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SendError, Sender};
use std::thread;

use serde::{Deserialize, Serialize};

use crate::lsp::host::Host;
use crate::lsp::{self, LspError, Server, Via};
use crate::model::{
    FileId, Language, Languages, LspStatus, Outline, Project, Relations, SymbolRef,
};
use crate::review::pull::PullError;
use crate::scan::diff::Against;
use crate::scan::diff::DiffError;
use crate::{scan, symbols};

/// How to open a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Project folder.
    pub root: PathBuf,
    /// Heat map window, in days. The prototype uses 90.
    pub churn_days: u32,
    /// Languages that the user added: see [`crate::languages::load`].
    pub languages: Languages,
    /// Branch, tag or commit to compare the current branch with.
    pub base: Option<Against>,
}

/// What the core tells the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// Files read so far.
    ScanProgress(usize),
    /// The files and modules of the project, while their content is still being read. Only
    /// before the first [`Event::ProjectReady`].
    ProjectDraft(Arc<Project>),
    /// Project ready. Replaces the previous one; the old ids are no longer valid.
    ProjectReady(Arc<Project>),
    /// Something extra could not be done; the rest goes on.
    Warning(String),
    /// The pull request asked for is not what is on the disk, so it was not compared. How to
    /// bring it is up to who shows the message.
    NotCheckedOut(String),
    /// The scan failed.
    ScanFailed(String),
    /// The LSP server changed state.
    Lsp {
        /// Language of the server. `.ts` and `.tsx` share one, under
        /// [`Language::TypeScript`].
        language: Language,
        /// New state.
        status: LspStatus,
    },
    /// Answer to [`Explorer::request_outline`].
    OutlineReady(Outline),
    /// Answer to [`Explorer::request_relations`].
    RelationsReady {
        /// Symbol asked about.
        symbol: SymbolRef,
        /// Its links.
        relations: Relations,
    },
    /// An LSP request failed.
    LspFailed {
        /// File of the request.
        file: FileId,
        /// Message to show.
        message: String,
    },
}

/// Request from the UI to the worker thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Symbols of a file.
    Outline(FileId),
    /// Links of a symbol.
    Relations(SymbolRef),
    /// Scan again.
    Rescan,
}

/// An open project. Dropping it stops the thread and the servers, without waiting
/// for them.
#[derive(Debug)]
pub struct Explorer {
    requests: Sender<Request>,
}

impl Explorer {
    /// Opens the project and starts scanning in the background. Failures arrive as
    /// [`Event::ScanFailed`].
    #[must_use]
    pub fn open(options: Options) -> (Self, Receiver<Event>) {
        Self::open_with(options, None)
    }

    /// The same, asking the language server of `host` whenever it has one for the file, so that
    /// there are not two of them for the same project.
    #[must_use]
    pub fn open_with(options: Options, host: Option<Box<dyn Host>>) -> (Self, Receiver<Event>) {
        let (requests, inbox) = mpsc::channel();
        let (outbox, events) = mpsc::channel();
        let failures = outbox.clone();
        let worker = thread::Builder::new()
            .name("explorer".into())
            .spawn(move || {
                // The error only says that the UI is gone: there is nobody to tell.
                let _ = work(&options, host, &inbox, &outbox);
            });
        if let Err(error) = worker {
            let _ = failures.send(Event::ScanFailed(format!(
                "could not start the scan: {error}"
            )));
        }
        (Self { requests }, events)
    }

    /// Requests the symbols of a file.
    pub fn request_outline(&self, file: FileId) {
        self.send(Request::Outline(file));
    }

    /// Requests the links of a symbol.
    pub fn request_relations(&self, symbol: SymbolRef) {
        self.send(Request::Relations(symbol));
    }

    /// Scans the project again.
    pub fn rescan(&self) {
        self.send(Request::Rescan);
    }

    fn send(&self, request: Request) {
        if self.requests.send(request).is_err() {
            tracing::error!(?request, "the explorer thread has ended");
        }
    }
}

/// What the worker thread keeps between requests.
#[derive(Default)]
struct Worker {
    /// Whoever already runs servers: the editor.
    host: Option<Box<dyn Host>>,
    /// Languages that the host answers about, as last told to the UI.
    shared: HashSet<Language>,
    project: Option<Arc<Project>>,
    /// Symbols already found, which [`Request::Relations`] points to.
    outlines: HashMap<FileId, Outline>,
    /// Running servers.
    servers: HashMap<Language, Server>,
    /// Languages whose server is not installed. They are not tried again before a new scan.
    missing: HashSet<Language>,
}

/// Worker thread loop. Ends when the [`Explorer`] is dropped or when nobody
/// receives the events any more.
fn work(
    options: &Options,
    host: Option<Box<dyn Host>>,
    inbox: &Receiver<Request>,
    outbox: &Sender<Event>,
) -> Result<(), SendError<Event>> {
    let mut worker = Worker {
        host,
        ..Worker::default()
    };
    scan_again(&mut worker, options, outbox)?;
    while let Ok(first) = inbox.recv() {
        for request in worth_answering(std::iter::once(first).chain(inbox.try_iter())) {
            match request {
                Request::Rescan => scan_again(&mut worker, options, outbox)?,
                Request::Outline(file) | Request::Relations(SymbolRef { file, .. }) => {
                    if let Some(event) = ask(&mut worker, request, file, outbox)? {
                        outbox.send(event)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Drops the requests that others made stale while the thread was busy. After a new
/// scan the ids change, so what came before it is lost; and only the last symbol asked
/// about is still on the screen.
fn worth_answering(requests: impl Iterator<Item = Request>) -> Vec<Request> {
    let mut kept: Vec<Request> = Vec::new();
    for request in requests {
        match request {
            Request::Rescan => kept.clear(),
            Request::Relations(_) => {
                kept.retain(|other| !matches!(other, Request::Relations(_)));
            }
            Request::Outline(_) => kept.retain(|other| *other != request),
        }
        kept.push(request);
    }
    kept
}

fn scan_again(
    worker: &mut Worker,
    options: &Options,
    outbox: &Sender<Event>,
) -> Result<(), SendError<Event>> {
    let event = scan_event(options, worker.project.is_none(), outbox);
    if let Event::ProjectReady(project) = &event {
        worker.project = Some(Arc::clone(project));
        worker.outlines.clear();
        worker.missing.clear();
    }
    outbox.send(event)
}

/// Answers from the text of the files, for a language without a server.
fn read(worker: &mut Worker, project: &Project, request: Request, file: FileId) -> Option<Event> {
    match request {
        Request::Outline(_) => Some(match symbols::outline(project, file) {
            Ok(outline) => {
                worker.outlines.insert(file, outline.clone());
                Event::OutlineReady(outline)
            }
            Err(error) => Event::LspFailed {
                file,
                message: error.to_string(),
            },
        }),
        Request::Relations(symbol) => {
            let data = worker.outlines.get(&file)?.symbols.get(symbol.index)?;
            let relations = symbols::relations(project, file, data);
            Some(Event::RelationsReady { symbol, relations })
        }
        Request::Rescan => None,
    }
}

/// Asks the LSP server about `file`, or reads the files if there is none. `None` if there is nothing to ask about.
fn ask(
    worker: &mut Worker,
    request: Request,
    file: FileId,
    outbox: &Sender<Event>,
) -> Result<Option<Event>, SendError<Event>> {
    let Some(project) = worker.project.clone() else {
        return Ok(None);
    };
    let Some(source) = project.files.get(file.0 as usize) else {
        return Ok(None);
    };
    let language = lsp::shared(source.language);
    // The server of the editor comes first, also for a language that has none here.
    let path = project.root.join(&source.path);
    let found = worker.host.as_deref().and_then(|host| host.server(&path));
    if let (Some(host), Some(encoding)) = (worker.host.as_deref(), found) {
        // One server for the project is enough.
        worker.servers.remove(&language);
        if worker.shared.insert(language) {
            outbox.send(lsp_event(language, LspStatus::Shared))?;
        }
        let via = Via::Host(host, encoding);
        let answer = answer(via, &project, request, file, &mut worker.outlines);
        return Ok(answer.unwrap_or_else(|error| {
            Some(Event::LspFailed {
                file,
                message: with_cause(&error),
            })
        }));
    }
    worker.shared.remove(&language);
    let command = lsp::server_of(&project.languages, language);
    let Some(command) = command.filter(|_| !worker.missing.contains(&language)) else {
        return Ok(read(worker, &project, request, file));
    };
    let failed = |error: &LspError| Event::LspFailed {
        file,
        message: with_cause(error),
    };

    let mut server = match worker.servers.remove(&language) {
        Some(server) => server,
        None => {
            outbox.send(lsp_event(language, LspStatus::Starting))?;
            let statuses = outbox.clone();
            let started = lsp::start(&project.root, language, command, move |status| {
                let _ = statuses.send(lsp_event(language, status));
            });
            match started {
                Ok(server) => server,
                Err(error) => {
                    let status = LspStatus::Unavailable(with_cause(&error));
                    outbox.send(lsp_event(language, status))?;
                    if matches!(error, LspError::ServerNotFound(_)) {
                        worker.missing.insert(language);
                        return Ok(read(worker, &project, request, file));
                    }
                    return Ok(Some(failed(&error)));
                }
            }
        }
    };

    let via = Via::Own(&mut server);
    let answer = answer(via, &project, request, file, &mut worker.outlines);
    match answer {
        Ok(event) => {
            worker.servers.insert(language, server);
            Ok(event)
        }
        // Dropping the server ends it; the next request starts another one.
        Err(error @ (LspError::ServerExited | LspError::Io(_))) => {
            outbox.send(lsp_event(
                language,
                LspStatus::Unavailable(with_cause(&error)),
            ))?;
            Ok(Some(failed(&error)))
        }
        Err(error) => {
            worker.servers.insert(language, server);
            Ok(Some(failed(&error)))
        }
    }
}

/// What a server, ours or not, says about the request.
fn answer(
    via: Via<'_>,
    project: &Project,
    request: Request,
    file: FileId,
    outlines: &mut HashMap<FileId, Outline>,
) -> Result<Option<Event>, LspError> {
    match request {
        Request::Outline(_) => lsp::outline(via, project, file).map(|outline| {
            outlines.insert(file, outline.clone());
            Some(Event::OutlineReady(outline))
        }),
        Request::Relations(symbol) => {
            let found = outlines
                .get(&file)
                .and_then(|outline| outline.symbols.get(symbol.index));
            match found {
                Some(data) => lsp::relations(via, project, data)
                    .map(|relations| Some(Event::RelationsReady { symbol, relations })),
                None => Ok(None),
            }
        }
        Request::Rescan => Ok(None),
    }
}

const fn lsp_event(language: Language, status: LspStatus) -> Event {
    Event::Lsp { language, status }
}

/// Scans the project, reporting progress, and returns the final event.
fn scan_event(options: &Options, is_first: bool, outbox: &Sender<Event>) -> Event {
    let progress = |files| {
        // Without a receiver, sending the final event is what ends the thread.
        let _ = outbox.send(Event::ScanProgress(files));
    };
    let found = |draft| {
        if is_first {
            let _ = outbox.send(Event::ProjectDraft(Arc::new(draft)));
        }
    };
    match scan::scan_in_steps(
        &options.root,
        options.churn_days,
        &options.languages,
        progress,
        found,
    ) {
        Ok((mut project, readings)) => {
            if let Some(base) = &options.base {
                match scan::diff::compare_read(&project, &readings, base) {
                    Ok(diff) => project.diff = Some(diff),
                    Err(error) => {
                        let message = with_cause(&error);
                        let _ = outbox.send(match error {
                            DiffError::Pull(PullError::NotCheckedOut(_)) => {
                                Event::NotCheckedOut(message)
                            }
                            _ => Event::Warning(message),
                        });
                    }
                }
            }
            Event::ProjectReady(Arc::new(project))
        }
        Err(error) => Event::ScanFailed(with_cause(&error)),
    }
}

/// Message of the error with its cause, which its `Display` leaves out.
fn with_cause(error: &dyn Error) -> String {
    match error.source() {
        Some(cause) => format!("{error}: {cause}"),
        None => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_requests_are_dropped() {
        let relations = |index| {
            Request::Relations(SymbolRef {
                file: FileId(1),
                index,
            })
        };
        let outline = Request::Outline(FileId(1));
        assert_eq!(
            worth_answering(
                [outline, relations(0), relations(1), outline, relations(2)].into_iter()
            ),
            [outline, relations(2)]
        );
        assert_eq!(
            worth_answering([relations(0), Request::Rescan, outline].into_iter()),
            [Request::Rescan, outline]
        );
    }
}
