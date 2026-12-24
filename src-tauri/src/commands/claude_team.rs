//! Commands about the people at this machine and what they may see of its
//! Claude sessions.

use claudette::claude_sessions::sharing::{Changed, Scope};
use claudette::claude_sessions::team::Member;
use tauri::State;

use super::claude_session::local_viewer;
use crate::state::AppState;

/// Everybody who is connected, and the person here.
#[tauri::command]
pub async fn list_team(state: State<'_, AppState>) -> Result<Vec<Member>, String> {
    let me = local_viewer(&state);
    Ok(state.claude_sessions.list_team(&me))
}

/// Open all sessions of a workspace to paired machines, the ones that come
/// later too.
#[tauri::command]
pub async fn set_workspace_shared(
    workspace_id: String,
    shared: bool,
    state: State<'_, AppState>,
) -> Result<Vec<Changed>, String> {
    let (scope, me) = (Scope::Workspace(workspace_id), local_viewer(&state));
    state.claude_sessions.share_all(scope, shared, &me).await
}

/// The same for all workspaces of a project.
#[tauri::command]
pub async fn set_project_shared(
    repository_id: String,
    shared: bool,
    state: State<'_, AppState>,
) -> Result<Vec<Changed>, String> {
    let (scope, me) = (Scope::Project(repository_id), local_viewer(&state));
    state.claude_sessions.share_all(scope, shared, &me).await
}

#[tauri::command]
pub fn list_shared_workspaces(state: State<'_, AppState>) -> Vec<String> {
    state.claude_sessions.shared_workspaces()
}

#[tauri::command]
pub fn list_shared_projects(state: State<'_, AppState>) -> Vec<String> {
    state.claude_sessions.shared_projects()
}
