use owlroom::db::Database;
use owlroom::scm::detect::remote_web_url;
use tauri::State;

use crate::state::AppState;

/// The branches of the repository that `folder` is in. Starts no `git`.
#[tauri::command]
pub async fn list_folder_branches(folder: String) -> Result<Vec<String>, String> {
    let look = move || owlroom::git::branches_at(std::path::Path::new(&folder));
    tokio::task::spawn_blocking(look)
        .await
        .map_err(|e| e.to_string())
}

/// Web page of a local repository's remote, or `None` when it has no remote
/// that maps to one.
#[tauri::command]
pub async fn get_repo_web_url(
    repo_id: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let repo = Database::open(&state.db_path)
        .and_then(|db| db.get_repository(&repo_id))
        .map_err(|e| e.to_string())?
        .ok_or("Repository not found")?;
    let remote = owlroom::git::get_remote_url(&repo.path, repo.default_remote.as_deref()).await;
    Ok(remote.ok().and_then(|url| remote_web_url(&url)))
}
