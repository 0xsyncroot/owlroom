//! Serves the web pages of a project to the frame that shows them, from this
//! machine or from a paired one. See `owlroom::workspace_files::page`.

use std::path::Path;
use std::sync::LazyLock;

use base64::Engine as _;
use owlroom::documents::protocol::MAIN_WEBVIEW;
use owlroom::workspace_files::page::{self, Answer, Asked, Request};
use owlroom::workspace_files::{METHODS, bytes_for_page};
use serde_json::json;
use tauri::http::{Response, StatusCode};
use tauri::{AppHandle, Builder, Manager, Wry};

use crate::remote::RemoteConnectionManager;
use crate::state::AppState;

static KEY: LazyLock<String> = LazyLock::new(|| uuid::Uuid::new_v4().simple().to_string());

/// What the address of each page begins with, see `Asked::key`.
#[tauri::command]
pub fn page_key() -> String {
    KEY.clone()
}

pub fn register(builder: Builder<Wry>) -> Builder<Wry> {
    builder.register_asynchronous_uri_scheme_protocol(page::SCHEME, |ctx, request, responder| {
        let app = ctx.app_handle().clone();
        let asked = page::request(&request.uri().to_string());
        let asked = asked.filter(|_| ctx.webview_label() == MAIN_WEBVIEW);
        tauri::async_runtime::spawn(async move {
            let answer = match asked {
                Some(Request::Script) => Some(page::script()),
                Some(Request::File(asked)) if asked.key == *KEY => file(&app, asked).await,
                _ => None,
            };
            responder.respond(response(&app, answer));
        });
    })
}

async fn file(app: &AppHandle, asked: Asked) -> Option<Answer> {
    let Asked {
        connection,
        workspace,
        path,
        ..
    } = asked;
    let bytes = match connection {
        None => {
            let state = app.state::<AppState>();
            let folder =
                crate::commands::files::workspace_ops::resolve_worktree_path(&workspace, &state)
                    .ok()?;
            bytes_for_page(Path::new(&folder), &path).await?
        }
        Some(connection) => {
            let params = json!({ "workspace_id": workspace, "relative_path": path });
            let manager = app.state::<RemoteConnectionManager>();
            let answer = manager
                .call(app, &connection, METHODS[2], params, None)
                .await;
            let file = &answer.ok()?["file"];
            let whole = file["truncated"] == false;
            let bytes = file["bytes_b64"].as_str().filter(|_| whole)?;
            base64::engine::general_purpose::STANDARD
                .decode(bytes)
                .ok()?
        }
    };
    Some(page::file(&path, bytes))
}

fn response(app: &AppHandle, answer: Option<Answer>) -> Response<Vec<u8>> {
    let status = match answer {
        Some(_) => StatusCode::OK,
        None => StatusCode::NOT_FOUND,
    };
    let answer = answer.unwrap_or(Answer {
        content_type: "text/plain".into(),
        body: Vec::new(),
    });
    let policy = page::policy(&crate::doc_protocol::app_origins(app));
    Response::builder()
        .status(status)
        .header("Content-Type", answer.content_type)
        .header("Content-Security-Policy", policy)
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer")
        .header("Cache-Control", "no-store")
        .body(answer.body)
        .unwrap_or_default()
}
