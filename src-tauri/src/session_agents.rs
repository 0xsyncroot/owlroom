//! Codex and Antigravity in the sessions of the desktop: which ones a session
//! can go to, and how it is opened with them. The rest is in
//! `owlroom::claude_sessions::agents`.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, State};

use owlroom::claude_sessions::agents::{
    Seat, SessionAgent, back_to_claude, launch,
    switch::{LEADS, SessionAgents},
};
use owlroom::claude_sessions::{NativeCommand, PermissionMode, SessionStart, fork};
use owlroom::db::Database;

use crate::claude_host::{Opening, why_only_claude};
use crate::state::AppState;

fn open_db(state: &AppState) -> Result<Database, String> {
    Database::open(&state.db_path).map_err(|e| e.to_string())
}

/// Where the conversation goes on with `agent`. Changes nothing.
pub(crate) fn seat(
    state: &AppState,
    id: &str,
    agent: SessionAgent,
    start: &SessionStart,
    worktree: &Path,
    config_dir: Option<PathBuf>,
) -> Result<Seat, String> {
    let config_dir = config_dir.ok_or("Claude's config folder is not known")?;
    Seat::of(&open_db(state)?, id, agent, start, worktree, config_dir)
}

impl Opening {
    /// The process starts right after this.
    pub(crate) async fn begin(
        self,
        state: &AppState,
        id: &str,
        turns: u32,
    ) -> Result<NativeCommand, String> {
        let (db_path, id) = (state.db_path.clone(), id.to_string());
        let begin = move || {
            let db = Database::open(&db_path).map_err(|e| e.to_string())?;
            let mut command = self.command;
            if let Some(seat) = self.seat {
                command.other = Some(Box::new(seat.take(&db, &id, turns)?));
                return Ok(command);
            }
            let noted = match &self.config_dir {
                Some(dir) => back_to_claude(&db, &id, &self.start, &self.worktree, dir),
                None => Ok(()),
            };
            if let Err(e) = noted {
                // Claude still has all that was said before.
                tracing::warn!(target: "owlroom::chat", chat_session_id = %id, "the way back to Claude: {e}");
            }
            fork::save(&db, &id, &self.start, turns)?;
            Ok(command)
        };
        let done = tokio::task::spawn_blocking(begin).await;
        done.map_err(|e| e.to_string())?
    }
}

/// Why this session has to stay with Claude, if it does.
fn blocked(state: &AppState, id: &str) -> Result<Option<&'static str>, String> {
    let live = state.claude_sessions.get(id);
    let is_limited = live.is_some_and(|live| {
        live.agent.is_claude() && live.permission_mode == PermissionMode::Limited
    });
    let db = open_db(state)?;
    let session = db.get_chat_session(id).map_err(|e| e.to_string())?;
    if session.is_some_and(|session| session.is_lead) {
        return Ok(Some(LEADS));
    }
    let why = why_only_claude(state, &db, id)?;
    // Code of a fork limits Claude, too: say what can be done about it.
    Ok(why.or(is_limited.then_some(launch::LIMITED)))
}

#[tauri::command]
pub async fn get_session_agents(
    chat_session_id: String,
    state: State<'_, AppState>,
) -> Result<SessionAgents, String> {
    let blocked = blocked(&state, &chat_session_id)?;
    let (claude, codex, antigravity) = tokio::join!(
        launch::is_installed(SessionAgent::Claude),
        launch::is_installed(SessionAgent::Codex),
        launch::is_installed(SessionAgent::Antigravity),
    );
    let installed = |agent| match agent {
        SessionAgent::Claude => claude,
        SessionAgent::Codex => codex,
        SessionAgent::Antigravity => antigravity,
    };
    SessionAgents::read(&open_db(&state)?, &chat_session_id, installed, blocked)
}

/// Hand the session to `agent`. It ends the one that runs; the next start of
/// the session is with the new one. Fails with
/// [`BUSY`](owlroom::claude_sessions::agents::switch::BUSY) when that would
/// lose something, unless `stop_work`.
#[tauri::command]
pub async fn switch_session_agent(
    chat_session_id: String,
    agent: SessionAgent,
    stop_work: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if !agent.is_claude() {
        if let Some(why) = blocked(&state, &chat_session_id)? {
            return Err(why.into());
        }
        if !launch::is_installed(agent).await {
            let err = owlroom::missing_cli::format_err(agent.program());
            return Err(crate::missing_cli::handle_err(&app, &err).unwrap_or(err));
        }
    }
    let sessions = &state.claude_sessions;
    sessions
        .switch_agent(&chat_session_id, agent, stop_work)
        .await
}
