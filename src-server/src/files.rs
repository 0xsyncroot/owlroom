//! The files of a workspace for the people who are connected.

use std::path::Path;
use std::sync::Arc;

use owlroom::claude_sessions::NOT_FOUND;
use owlroom::db::Database;
use owlroom::workspace_files;
use serde_json::Value;

use crate::ws::ServerState;

/// As the desktop app: only where one of its sessions is shared.
pub async fn look(state: &Arc<ServerState>, method: &str, params: &Value) -> Result<Value, String> {
    let id = params["workspace_id"].as_str().unwrap_or_default();
    let folder = {
        let db = Database::open(&state.db_path).map_err(|e| e.to_string())?;
        let claude = crate::claude_host::sessions(state);
        let sessions = db.list_chat_sessions_for_workspace(id, false);
        if !sessions.is_ok_and(|all| all.iter().any(|s| claude.is_shared(&s.id))) {
            return Err(NOT_FOUND.into());
        }
        let all = db.list_workspaces().map_err(|e| e.to_string())?;
        let workspace = all.into_iter().find(|workspace| workspace.id == id);
        workspace.and_then(|workspace| workspace.worktree_path)
    };
    let folder = folder.ok_or("Workspace has no folder")?;
    workspace_files::serve(method, Path::new(&folder), params).await
}
