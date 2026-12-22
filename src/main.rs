use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer, LspService, Server};

#[path = "lsp/dts.rs"]
mod dts;
#[path = "lsp/macros.rs"]
mod macros;
#[path = "lsp/render.rs"]
mod render;

#[derive(Default)]
struct Backend {
    documents: RwLock<HashMap<Url, Arc<str>>>,
    devicetree: OnceLock<Arc<Mutex<dts::DtsFile>>>,
}

#[tower_lsp::async_trait]
impl LanguageServer for Backend {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        let root = std::env::var_os("DEVICETREE_MAPPER_WORKTREE_ROOT")
            .map(PathBuf::from)
            .or_else(|| {
                params
                    .root_uri
                    .as_ref()
                    .or_else(|| Some(&params.workspace_folders.as_ref()?.first()?.uri))?
                    .to_file_path()
                    .ok()
            });
        let build = params
            .initialization_options
            .as_ref()
            .and_then(|options| options.get("buildDirectory"))
            .and_then(|value| value.as_str())
            .filter(|path| !path.is_empty())
            .unwrap_or("build");
        let build = PathBuf::from(build);
        let build = if build.is_absolute() {
            Some(build)
        } else {
            root.as_ref().map(|root| root.join(build))
        };
        if let Some(build) = build {
            let path = build.join("zephyr").join("zephyr.dts");
            let _ = self.devicetree.set(Arc::new(Mutex::new(dts::DtsFile::new(
                path,
                root.as_deref(),
            ))));
        }

        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                position_encoding: Some(PositionEncodingKind::UTF16),
                text_document_sync: Some(TextDocumentSyncCapability::Options(
                    TextDocumentSyncOptions {
                        open_close: Some(true),
                        change: Some(TextDocumentSyncKind::FULL),
                        ..Default::default()
                    },
                )),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "DeviceTree Mapper".into(),
                version: Some(env!("CARGO_PKG_VERSION").into()),
            }),
        })
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let document = params.text_document;
        self.documents
            .write()
            .unwrap()
            .insert(document.uri, document.text.into());
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        if let Some(change) = params.content_changes.into_iter().last()
            && let Some(document) = self
                .documents
                .write()
                .unwrap()
                .get_mut(&params.text_document.uri)
        {
            *document = change.text.into();
        }
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        self.documents
            .write()
            .unwrap()
            .remove(&params.text_document.uri);
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let TextDocumentPositionParams {
            text_document,
            position,
        } = params.text_document_position_params;

        let source = self
            .documents
            .read()
            .unwrap()
            .get(&text_document.uri)
            .cloned();
        let Some(source) = source else {
            return Ok(None);
        };
        let Some((lookup, range)) = macros::at_position(&source, position) else {
            return Ok(None);
        };
        let Some(devicetree) = self.devicetree.get().cloned() else {
            return Ok(None);
        };

        let markdown =
            tokio::task::spawn_blocking(move || devicetree.lock().unwrap().hover(&lookup))
                .await
                .map_err(|_| tower_lsp::jsonrpc::Error::internal_error())?;

        Ok(markdown.map(|value| Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value,
            }),
            range: Some(range),
        }))
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}

#[tokio::main]
async fn main() {
    let (service, socket) = LspService::new(|_: Client| Backend::default());
    Server::new(tokio::io::stdin(), tokio::io::stdout(), socket)
        .serve(service)
        .await;
}
