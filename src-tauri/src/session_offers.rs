//! What the program of a session has to choose from, for the menus of the
//! window. The rest is in `owlroom::claude_sessions::offers`.

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use owlroom::claude_sessions::agents::SessionAgent;
use owlroom::claude_sessions::launch::About;
use owlroom::claude_sessions::offers::{self, ModelChoice, ModelOffers, ServerSeen};
use owlroom::claude_sessions::{CommandShell, NOT_FOUND, command_shell};
use owlroom::db::{Database, RepositoryMcpServer};

use crate::claude_host::question;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct SessionModels {
    pub agent: SessionAgent,
    #[serde(flatten)]
    pub offers: ModelOffers,
    /// What a person chose for this session. Claude keeps that itself.
    pub chosen: ModelChoice,
}

/// The models that the session can go on with, as its program names them.
#[tauri::command]
pub async fn get_session_models(
    chat_session_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SessionModels, String> {
    let (agent, command) = question(&app, &chat_session_id, About::Models).await?;
    let offers = offers::models(agent, &command).await?;
    let db = Database::open(&state.db_path).map_err(|e| e.to_string())?;
    let known = db.session_agents(&chat_session_id);
    let known = known.map_err(|e| e.to_string())?.into_iter();
    let chosen = known
        .filter(|row| row.agent == agent.id())
        .map(|row| ModelChoice {
            model: row.model,
            effort: row.effort,
        })
        .next();
    Ok(SessionModels {
        agent,
        offers,
        chosen: chosen.unwrap_or_default(),
    })
}

/// Go on with another model of Codex or Antigravity. It ends the one that
/// runs; the next start of the session is with the new one, in the same
/// conversation. Fails with
/// [`BUSY`](owlroom::claude_sessions::agents::switch::BUSY) while it works.
#[tauri::command]
pub async fn change_session_model(
    chat_session_id: String,
    agent: SessionAgent,
    model: String,
    effort: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let choice = ModelChoice {
        model: Some(model),
        effort,
    };
    let sessions = &state.claude_sessions;
    sessions.change_model(&chat_session_id, agent, choice).await
}

/// What Claude's commands run in. Nothing except on Windows.
#[tauri::command]
pub async fn get_session_shell(
    chat_session_id: String,
    app: AppHandle,
) -> Result<Option<CommandShell>, String> {
    if !cfg!(windows) {
        return Ok(None);
    }
    let (agent, command) = question(&app, &chat_session_id, About::Models).await?;
    Ok(agent.is_claude().then(|| command_shell(&command)).flatten())
}

/// The MCP servers of the session. It takes seconds until all have answered:
/// `seen` gets what is known until then.
#[tauri::command]
pub async fn get_session_servers(
    chat_session_id: String,
    seen: Channel<Vec<ServerSeen>>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<ServerSeen>, String> {
    let (agent, command) = question(&app, &chat_session_id, About::Servers).await?;
    let handed = handed_servers(&state, &chat_session_id)?;
    let tell = |now: &[ServerSeen]| {
        let _ = seen.send(now.to_vec());
    };
    offers::servers(agent, &command, &handed, tell).await
}

/// The servers that the app gives to a Claude in this project.
fn handed_servers(state: &AppState, id: &str) -> Result<Vec<RepositoryMcpServer>, String> {
    let db = Database::open(&state.db_path).map_err(|e| e.to_string())?;
    let session = db.get_chat_session(id).map_err(|e| e.to_string())?;
    let session = session.ok_or(NOT_FOUND)?;
    let project = db.workspace_repository_id(&session.workspace_id);
    let project = project.map_err(|e| e.to_string())?.ok_or(NOT_FOUND)?;
    db.list_repository_mcp_servers(&project)
        .map_err(|e| e.to_string())
}
