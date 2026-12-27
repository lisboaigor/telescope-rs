//! Talks to the project's LSP server, on demand.
//!
//! The explorer starts its own server over stdin/stdout, one per language, the
//! first time it needs it (ADR 0002). Without a server the UI keeps working: only
//! symbols and relations are missing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lsp_types::notification::{DidCloseTextDocument, DidOpenTextDocument, Initialized};
use lsp_types::request::GotoImplementationParams;
use lsp_types::request::{
    CallHierarchyIncomingCalls, CallHierarchyOutgoingCalls, CallHierarchyPrepare,
    DocumentSymbolRequest, GotoImplementation, Initialize, References,
};
use lsp_types::{
    CallHierarchyIncomingCallsParams, CallHierarchyItem, CallHierarchyOutgoingCallsParams,
    CallHierarchyPrepareParams, CallHierarchyServerCapability, ClientCapabilities,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, DocumentSymbolClientCapabilities,
    DocumentSymbolParams, DynamicRegistrationClientCapabilities, GeneralClientCapabilities,
    GotoDefinitionResponse, ImplementationProviderCapability, InitializeParams, InitializedParams,
    OneOf, PositionEncodingKind, ReferenceContext, ReferenceParams, ServerCapabilities,
    TextDocumentClientCapabilities, TextDocumentIdentifier, TextDocumentItem,
    TextDocumentPositionParams, Uri, WindowClientCapabilities, WorkspaceFolder,
};
use serde_json::{Value, json};

use crate::model::{
    FileId, Language, Languages, LspStatus, Outline, Project, Relations, Server as ServerCommand,
    Symbol, SymbolKind, SymbolTarget,
};
use crate::query;
use client::{Client, notify, request};
use convert::Encoding;
use host::Host;

pub mod client;
pub mod convert;
pub mod host;
pub mod transport;

/// Failure talking to the server.
#[derive(Debug, thiserror::Error)]
pub enum LspError {
    /// The program is not installed. The UI shows which command is missing.
    #[error("{0} not found")]
    ServerNotFound(String),
    /// The process ended in the middle of the conversation.
    #[error("the LSP server exited")]
    ServerExited,
    /// The server did not answer in time.
    #[error("the LSP server did not answer {0}")]
    Timeout(&'static str),
    /// The server refused the request.
    #[error("the LSP server refused {method}: {message}")]
    Rejected {
        /// Method requested.
        method: &'static str,
        /// Message from the server.
        message: String,
    },
    /// The server of the editor failed.
    #[error("{0}")]
    Host(String),
    /// The server does not have the feature.
    #[error("the LSP server does not support {0}")]
    Unsupported(&'static str),
    /// The path cannot be sent to the server.
    #[error("{0} cannot be written as an address")]
    InvalidPath(PathBuf),
    /// Message that breaks the protocol.
    #[error("invalid LSP message")]
    Protocol(#[from] serde_json::Error),
    /// Read or write error.
    #[error("failure talking to the LSP server")]
    Io(#[from] std::io::Error),
}

/// Program, arguments and name in the protocol of the server for a language. `None` if there is
/// none to start.
#[must_use]
pub fn server_of(languages: &Languages, language: Language) -> Option<ServerCommand> {
    let server = |command: &[&str], language_id: &str| ServerCommand {
        command: command.iter().map(|&part| part.to_owned()).collect(),
        language_id: language_id.to_owned(),
    };
    const TYPESCRIPT: &[&str] = &["typescript-language-server", "--stdio"];
    match language {
        Language::Rust => Some(server(&["rust-analyzer"], "rust")),
        Language::TypeScript | Language::Tsx | Language::JavaScript => {
            Some(server(TYPESCRIPT, "typescript"))
        }
        Language::Added(_) => languages.description(language)?.server.clone(),
        Language::Unknown => None,
    }
}

/// The language whose server answers about this one: `.ts`, `.tsx` and `.js` share theirs.
#[must_use]
pub const fn shared(language: Language) -> Language {
    match language {
        Language::Tsx | Language::JavaScript => Language::TypeScript,
        language => language,
    }
}

/// How long to wait for an answer. Right after starting, a server may take a while.
const TIMEOUT: Duration = Duration::from_secs(30);

/// A running server, already initialized.
#[derive(Debug)]
pub struct Server {
    client: Client,
    language_id: String,
    encoding: Encoding,
    capabilities: ServerCapabilities,
    /// The file the server has open and the text it was given.
    open: Option<(Uri, String)>,
}

/// Starts the server and completes `initialize` and `initialized`. `on_status` hears
/// whether it is still reading the project.
///
/// # Errors
///
/// [`LspError::ServerNotFound`] or an initialization failure.
pub fn start(
    root: &Path,
    language: Language,
    server: ServerCommand,
    on_status: impl Fn(LspStatus) + Send + 'static,
) -> Result<Server, LspError> {
    let mut client = client::spawn(&server.command, root, on_status)?;
    let params = initialize_params(root, language)?;
    let answer = request::<Initialize>(&mut client, params, TIMEOUT)?;
    notify::<Initialized>(&mut client, InitializedParams {})?;
    let encoding = match &answer.capabilities.position_encoding {
        Some(encoding) if *encoding == PositionEncodingKind::UTF8 => Encoding::Utf8,
        _ => Encoding::Utf16,
    };
    Ok(Server {
        client,
        language_id: server.language_id,
        encoding,
        capabilities: answer.capabilities,
        open: None,
    })
}

#[allow(deprecated)] // `root_uri`: older servers do not know `workspace_folders`.
fn initialize_params(root: &Path, language: Language) -> Result<InitializeParams, LspError> {
    let uri = address(root)?;
    Ok(InitializeParams {
        process_id: Some(std::process::id()),
        root_uri: Some(uri.clone()),
        workspace_folders: Some(vec![WorkspaceFolder {
            uri,
            name: root.to_string_lossy().into_owned(),
        }]),
        capabilities: ClientCapabilities {
            general: Some(GeneralClientCapabilities {
                position_encodings: Some(vec![
                    PositionEncodingKind::UTF8,
                    PositionEncodingKind::UTF16,
                ]),
                ..GeneralClientCapabilities::default()
            }),
            text_document: Some(TextDocumentClientCapabilities {
                document_symbol: Some(DocumentSymbolClientCapabilities {
                    hierarchical_document_symbol_support: Some(true),
                    ..DocumentSymbolClientCapabilities::default()
                }),
                call_hierarchy: Some(DynamicRegistrationClientCapabilities::default()),
                ..TextDocumentClientCapabilities::default()
            }),
            window: Some(WindowClientCapabilities {
                work_done_progress: Some(true),
                ..WindowClientCapabilities::default()
            }),
            experimental: Some(json!({ "serverStatusNotification": true })),
            ..ClientCapabilities::default()
        },
        initialization_options: match language {
            Language::Rust => Some(rust_analyzer_options(root)),
            _ => None,
        },
        ..InitializeParams::default()
    })
}

/// Keeps rust-analyzer from writing to the project and from running its code: no
/// `cargo check`, build scripts or procedural macros. Without a `Cargo.lock`, reading
/// the dependencies would create one; `--locked` makes it do without them instead.
fn rust_analyzer_options(root: &Path) -> Value {
    let arguments: &[&str] = if root.join("Cargo.lock").exists() {
        &[]
    } else {
        &["--locked"]
    };
    json!({
        "cargo": {
            "buildScripts": { "enable": false },
            "metadataExtraArgs": arguments,
        },
        "procMacro": { "enable": false },
        "checkOnSave": false,
    })
}

/// Who answers.
#[derive(Debug)]
pub enum Via<'a> {
    /// A server that the explorer started.
    Own(&'a mut Server),
    /// The one of the editor, which counts columns in this way.
    Host(&'a dyn Host, Encoding),
}

/// A file that the server can be asked about.
struct Document {
    id: TextDocumentIdentifier,
    path: PathBuf,
    /// The text on disk, which the positions are about.
    text: String,
    encoding: Encoding,
}

impl Via<'_> {
    fn open(&mut self, path: &Path) -> Result<Document, LspError> {
        let (id, text, encoding) = match self {
            Self::Own(server) => {
                let id = open_file(server, path)?;
                (id, open_text(server).to_owned(), server.encoding)
            }
            // The editor shows the file to its server by itself.
            Self::Host(_, encoding) => {
                let id = TextDocumentIdentifier {
                    uri: address(path)?,
                };
                let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
                (id, text, *encoding)
            }
        };
        Ok(Document {
            id,
            path: path.to_owned(),
            text,
            encoding,
        })
    }

    /// A server that does not announce a feature does not get the request. The editor checks its
    /// own.
    fn check<R: lsp_types::request::Request>(
        &self,
        has: impl Fn(&ServerCapabilities) -> bool,
    ) -> Result<(), LspError> {
        match self {
            Self::Own(server) if !has(&server.capabilities) => {
                Err(LspError::Unsupported(R::METHOD))
            }
            _ => Ok(()),
        }
    }

    fn request<R: lsp_types::request::Request>(
        &mut self,
        document: &Document,
        params: R::Params,
    ) -> Result<R::Result, LspError> {
        match self {
            Self::Own(server) => request::<R>(&mut server.client, params, TIMEOUT),
            Self::Host(host, _) => {
                let params = serde_json::to_value(params)?;
                let result = host
                    .request(&document.path, R::METHOD, params)
                    .map_err(LspError::Host)?;
                Ok(serde_json::from_value(result)?)
            }
        }
    }
}

/// Symbols of the file (`textDocument/documentSymbol`).
///
/// # Errors
///
/// See [`LspError`].
pub fn outline(mut via: Via<'_>, project: &Project, file: FileId) -> Result<Outline, LspError> {
    let path = absolute(project, file);
    let document = via.open(&path)?;
    via.check::<DocumentSymbolRequest>(|has| {
        matches!(
            has.document_symbol_provider,
            Some(OneOf::Left(true) | OneOf::Right(_))
        )
    })?;
    let answer = via.request::<DocumentSymbolRequest>(
        &document,
        DocumentSymbolParams {
            text_document: document.id.clone(),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    )?;
    let symbols = answer.map_or_else(Vec::new, |answer| {
        convert::symbols(&path, &document.text, &answer, document.encoding)
    });
    Ok(Outline { file, symbols })
}

/// Links of the symbol: `callHierarchy/*`, `textDocument/implementation` or
/// `textDocument/references`, depending on its kind.
///
/// # Errors
///
/// See [`LspError`].
pub fn relations(
    mut via: Via<'_>,
    project: &Project,
    symbol: &Symbol,
) -> Result<Relations, LspError> {
    let document = via.open(&symbol.location.path)?;
    let position = TextDocumentPositionParams {
        text_document: document.id.clone(),
        // The position of the name, not of the beginning of the declaration.
        position: convert::position(&document.text, &symbol.location, document.encoding),
    };
    match symbol.kind {
        SymbolKind::Function | SymbolKind::Method => calls(&mut via, &document, project, position),
        SymbolKind::Interface => implementations(&mut via, &document, project, position),
        _ => references(&mut via, &document, project, position),
    }
}

fn calls(
    via: &mut Via<'_>,
    document: &Document,
    project: &Project,
    position: TextDocumentPositionParams,
) -> Result<Relations, LspError> {
    via.check::<CallHierarchyPrepare>(|has| {
        !matches!(
            has.call_hierarchy_provider,
            None | Some(CallHierarchyServerCapability::Simple(false))
        )
    })?;
    let items = via.request::<CallHierarchyPrepare>(
        document,
        CallHierarchyPrepareParams {
            text_document_position_params: position,
            work_done_progress_params: Default::default(),
        },
    )?;
    let Some(item) = items.into_iter().flatten().next() else {
        return Ok(Relations::Calls {
            callers: Vec::new(),
            callees: Vec::new(),
        });
    };
    let incoming = via.request::<CallHierarchyIncomingCalls>(
        document,
        CallHierarchyIncomingCallsParams {
            item: item.clone(),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    )?;
    let outgoing = via.request::<CallHierarchyOutgoingCalls>(
        document,
        CallHierarchyOutgoingCallsParams {
            item,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    )?;

    let mut sources = Sources::default();
    let mut target = |item: CallHierarchyItem| {
        let path = convert::path(&item.uri)?;
        let position = item.selection_range.start;
        Some(SymbolTarget {
            label: item.name,
            file: query::file_at(project, &path),
            location: convert::location(&path, sources.get(&path), position, document.encoding),
        })
    };
    Ok(Relations::Calls {
        callers: incoming
            .into_iter()
            .flatten()
            .filter_map(|call| target(call.from))
            .collect(),
        callees: outgoing
            .into_iter()
            .flatten()
            .filter_map(|call| target(call.to))
            .collect(),
    })
}

fn implementations(
    via: &mut Via<'_>,
    document: &Document,
    project: &Project,
    position: TextDocumentPositionParams,
) -> Result<Relations, LspError> {
    via.check::<GotoImplementation>(|has| {
        !matches!(
            has.implementation_provider,
            None | Some(ImplementationProviderCapability::Simple(false))
        )
    })?;
    let answer = via.request::<GotoImplementation>(
        document,
        GotoImplementationParams {
            text_document_position_params: position,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    )?;
    let places = match answer {
        None => Vec::new(),
        Some(GotoDefinitionResponse::Scalar(place)) => vec![place],
        Some(GotoDefinitionResponse::Array(places)) => places,
        Some(GotoDefinitionResponse::Link(links)) => links
            .into_iter()
            .map(|link| lsp_types::Location::new(link.target_uri, link.target_selection_range))
            .collect(),
    };
    let targets = lines_of(project, places, document.encoding);
    Ok(Relations::Implementations(targets))
}

fn references(
    via: &mut Via<'_>,
    document: &Document,
    project: &Project,
    position: TextDocumentPositionParams,
) -> Result<Relations, LspError> {
    via.check::<References>(|has| {
        matches!(
            has.references_provider,
            Some(OneOf::Left(true) | OneOf::Right(_))
        )
    })?;
    let places = via.request::<References>(
        document,
        ReferenceParams {
            text_document_position: position,
            context: ReferenceContext {
                include_declaration: false,
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    )?;
    let targets = lines_of(project, places.unwrap_or_default(), document.encoding);
    Ok(Relations::References(targets))
}

/// Targets named after the line of code they are on, in file order.
fn lines_of(
    project: &Project,
    places: Vec<lsp_types::Location>,
    encoding: Encoding,
) -> Vec<SymbolTarget> {
    let mut sources = Sources::default();
    let mut targets: Vec<_> = places
        .into_iter()
        .filter_map(|place| {
            let path = convert::path(&place.uri)?;
            let source = sources.get(&path);
            let start = place.range.start;
            Some(SymbolTarget {
                label: convert::line(source, start.line).trim().to_owned(),
                file: query::file_at(project, &path),
                location: convert::location(&path, source, start, encoding),
            })
        })
        .collect();
    targets.sort_by(|a, b| {
        let key = |target: &SymbolTarget| (target.location.line, target.location.column);
        (a.location.path.cmp(&b.location.path)).then_with(|| key(a).cmp(&key(b)))
    });
    targets
}

/// Text of the files already read while answering one request.
#[derive(Default)]
struct Sources(HashMap<PathBuf, String>);

impl Sources {
    fn get(&mut self, path: &Path) -> &str {
        self.0
            .entry(path.to_path_buf())
            .or_insert_with(|| std::fs::read_to_string(path).unwrap_or_default())
    }
}

/// Makes `path` the open file of the server, with the text that is on disk now.
fn open_file(server: &mut Server, path: &Path) -> Result<TextDocumentIdentifier, LspError> {
    let uri = address(path)?;
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let document = TextDocumentIdentifier { uri: uri.clone() };
    let is_open = matches!(&server.open, Some(open) if *open == (uri.clone(), text.clone()));
    if is_open {
        return Ok(document);
    }
    if let Some((uri, _)) = server.open.take() {
        let params = DidCloseTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
        };
        notify::<DidCloseTextDocument>(&mut server.client, params)?;
    }
    let params = DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: match path.extension().and_then(|extension| extension.to_str()) {
                Some("tsx") => "typescriptreact",
                Some("js" | "mjs" | "cjs") => "javascript",
                Some("jsx") => "javascriptreact",
                _ => &server.language_id,
            }
            .into(),
            version: 0,
            text: text.clone(),
        },
    };
    notify::<DidOpenTextDocument>(&mut server.client, params)?;
    server.open = Some((uri, text));
    Ok(document)
}

fn open_text(server: &Server) -> &str {
    server.open.as_ref().map_or("", |(_, text)| text)
}

fn absolute(project: &Project, file: FileId) -> PathBuf {
    project.root.join(&project.files[file.0 as usize].path)
}

fn address(path: &Path) -> Result<Uri, LspError> {
    convert::uri(path).ok_or_else(|| LspError::InvalidPath(path.to_path_buf()))
}
