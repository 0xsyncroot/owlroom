//! Commands about the people at this machine and what they may see of its
//! Claude sessions.

use owlroom::claude_sessions::sharing::{Changed, Scope};
use owlroom::claude_sessions::team::Member;
use owlroom::model::Person;
use tauri::State;

use super::claude_session::local_viewer;
use crate::state::AppState;

/// Everybody who is connected, and the person here.
#[tauri::command]
pub async fn list_team(state: State<'_, AppState>) -> Result<Vec<Member>, String> {
    let me = local_viewer(&state);
    Ok(state.claude_sessions.list_team(&me))
}

/// Call somebody who joined so, for everybody, until they change it themselves.
/// An empty name gives them their own again.
#[tauri::command]
pub async fn rename_team_member(
    id: String,
    person: Person,
    state: State<'_, AppState>,
) -> Result<Person, String> {
    let pairing = state.claude_sessions.pairing_of(&id);
    let pairing = pairing.ok_or("They are no longer in the team")?;
    #[cfg(feature = "server")]
    {
        let server = state.local_server.read().await;
        let people = server.as_ref().map(|server| server.handle.people());
        drop(server);
        people
            .ok_or("Sharing is off")?
            .call(&pairing, &person)
            .await
    }
    #[cfg(not(feature = "server"))]
    {
        let _ = (pairing, person);
        Err("Sharing is off".to_string())
    }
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
