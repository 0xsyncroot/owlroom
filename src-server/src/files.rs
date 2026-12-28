//! The files of a workspace for the people who are connected.

use std::path::Path;
use std::sync::Arc;

use owlroom::claude_sessions::NOT_FOUND;
use owlroom::db::Database;
use owlroom::workspace_files;
use serde_json::Value;

use crate::ws::ServerState;

/// As the desktop app: only where one of its sessions is shared.
fn is_shown(state: &Arc<ServerState>, db: &Database, workspace_id: &str) -> bool {
    let claude = crate::claude_host::sessions(state);
    let sessions = db.list_chat_sessions_for_workspace(workspace_id, false);
    sessions.is_ok_and(|all| all.iter().any(|s| claude.is_shared(&s.id)))
}

/// Before the files of a workspace, or which of them changed, are shown.
pub fn check_is_shown(state: &Arc<ServerState>, workspace_id: &str) -> Result<(), String> {
    let db = Database::open(&state.db_path).map_err(|e| e.to_string())?;
    let shown = is_shown(state, &db, workspace_id);
    shown.then_some(()).ok_or_else(|| NOT_FOUND.into())
}

pub async fn look(state: &Arc<ServerState>, method: &str, params: &Value) -> Result<Value, String> {
    let id = params["workspace_id"].as_str().unwrap_or_default();
    let folder = {
        let db = Database::open(&state.db_path).map_err(|e| e.to_string())?;
        if !is_shown(state, &db, id) {
            return Err(NOT_FOUND.into());
        }
        let all = db.list_workspaces().map_err(|e| e.to_string())?;
        let workspace = all.into_iter().find(|workspace| workspace.id == id);
        workspace.and_then(|workspace| workspace.worktree_path)
    };
    let folder = folder.ok_or("Workspace has no folder")?;
    workspace_files::serve(method, Path::new(&folder), params).await
}

/// Before the changes of a file in `folder` are read, which the client names.
/// Git shows files of any folder, so it must be the one of a workspace that
/// [`is_shown`].
pub fn check_is_a_workspaces(state: &Arc<ServerState>, folder: &str) -> Result<(), String> {
    let db = Database::open(&state.db_path).map_err(|e| e.to_string())?;
    let there = db.workspaces_in_folder(folder).map_err(|e| e.to_string())?;
    let shown = there.iter().any(|id| is_shown(state, &db, id));
    shown.then_some(()).ok_or_else(|| NOT_FOUND.into())
}

#[cfg(test)]
mod tests {
    use owlroom::model::{AgentStatus, CodeTrust, Repository, Workspace, WorkspaceStatus};
    use serde_json::json;

    use super::*;

    /// The client names the folder whose changes it wants to see.
    #[tokio::test]
    async fn changes_are_only_read_in_the_folder_of_a_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let (ours, other) = (dir.path().join("ours"), dir.path().join("other"));
        for folder in [&ours, &other] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("new.txt"), "what it says\n").unwrap();
        }
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let db_path = dir.path().join("test.db");
        let db = Database::open(&db_path).unwrap();
        db.insert_repository(&Repository {
            id: "r1".into(),
            path: text(&ours),
            name: "r1".into(),
            path_slug: "r1".into(),
            icon: None,
            created_at: String::new(),
            setup_script: None,
            custom_instructions: None,
            sort_order: 0,
            branch_rename_preferences: None,
            setup_script_auto_run: false,
            archive_script: None,
            archive_script_auto_run: false,
            base_branch: Some("main".into()),
            default_remote: None,
            required_inputs: None,
            path_valid: true,
        })
        .unwrap();
        db.insert_workspace(&Workspace {
            id: "w1".into(),
            repository_id: "r1".into(),
            name: "w1".into(),
            branch_name: String::new(),
            worktree_path: Some(text(&ours)),
            status: WorkspaceStatus::Active,
            agent_status: AgentStatus::Idle,
            status_line: String::new(),
            created_at: String::new(),
            sort_order: 0,
            input_values: None,
            sleeping: false,
            in_project: true,
            code_trust: CodeTrust::Trusted,
        })
        .unwrap();
        let sessions = db.list_chat_sessions_for_workspace("w1", false).unwrap();
        assert!(!sessions.is_empty());
        let state = Arc::new(ServerState::new(db_path, dir.path().join("worktrees")));

        let look = |method: &'static str, folder: String| {
            let state = state.clone();
            let params = json!({
                "worktree_path": folder,
                "merge_base": "HEAD",
                "commit_hash": "0123abc",
                "file_path": "new.txt",
                "diff_layer": "untracked",
            });
            async move { crate::handler::dispatch(&state, method, params).await }
        };
        let shown = look("load_file_diff", text(&ours)).await.unwrap();
        assert!(shown.to_string().contains("what it says"), "{shown}");
        for method in ["load_file_diff", "load_commit_file_diff"] {
            for folder in [text(&other), text(&ours.join("../other")), String::new()] {
                let refused = look(method, folder.clone()).await;
                assert_eq!(refused, Err(NOT_FOUND.into()), "{method} {folder}");
            }
        }

        // Nor once none of its sessions is shared.
        for session in sessions {
            crate::claude_host::sessions(&state).set_shared(&session.id, false);
        }
        for method in ["load_file_diff", "load_commit_file_diff"] {
            assert_eq!(look(method, text(&ours)).await, Err(NOT_FOUND.into()));
        }
        let changes = json!({ "workspace_id": "w1" });
        let changes = crate::handler::dispatch(&state, "load_diff_files", changes).await;
        assert_eq!(changes, Err(NOT_FOUND.into()));
    }
}
