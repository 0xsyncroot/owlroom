use tauri::{AppHandle, Emitter};

use claudette::agent::{self, NamingTarget};
use claudette::db::Database;
use claudette::env::WorkspaceEnv;
use claudette::ops::workspace_title::rename_to_free;

/// Background task: generate a descriptive branch name via the active model
/// group's naming model and rename the workspace's branch + DB record. All
/// failures are non-fatal.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn try_auto_rename(
    ws_id: &str,
    worktree_path: &str,
    old_name: &str,
    old_branch: &str,
    prompt: &str,
    branch_rename_preferences: Option<&str>,
    db_path: &std::path::Path,
    app: &AppHandle,
    ws_env: &WorkspaceEnv,
    naming_target: &NamingTarget,
) {
    // Ask the active model group's naming model for a branch name slug.
    let slug = match agent::generate_branch_name_with_target(
        prompt,
        worktree_path,
        branch_rename_preferences,
        Some(ws_env),
        naming_target,
    )
    .await
    {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(
                target: "claudette::chat",
                workspace_id = %ws_id,
                harness = ?naming_target.runtime.harness,
                naming_model = naming_target.model.as_deref().unwrap_or("<default>"),
                error = %e,
                "auto-rename: generate_branch_name failed",
            );
            return;
        }
    };

    // Resolve the configured branch prefix.
    let prefix = {
        let db = match Database::open(db_path) {
            Ok(db) => db,
            Err(e) => {
                tracing::warn!(
                    target: "claudette::chat",
                    workspace_id = %ws_id,
                    error = %e,
                    "auto-rename: Database::open failed (reading branch prefix)",
                );
                return;
            }
        };
        let (mode, custom) = claudette::ops::workspace::read_branch_prefix_settings(&db);
        // Drop db before the async call (Database is not Sync).
        drop(db);
        claudette::ops::workspace::resolve_branch_prefix(&mode, &custom).await
    };

    let failed = |error: String| {
        tracing::warn!(
            target: "claudette::chat",
            workspace_id = %ws_id,
            slug = %slug,
            error = %error,
            "auto-rename: the workspace keeps its name",
        );
    };
    let db = match Database::open(db_path) {
        Ok(db) => db,
        Err(e) => return failed(e.to_string()),
    };
    let old = (old_name, old_branch);
    match rename_to_free(db, ws_id, old, worktree_path, &prefix, &slug).await {
        Ok(Some(renamed)) => {
            let _ = app.emit("workspace-renamed", &renamed);
        }
        // Without this log it silently stays on its placeholder name: the
        // one-shot claim is not given back.
        Ok(None) => failed("all candidate names are taken".to_string()),
        Err(e) => failed(e),
    }
}

/// Background task: ask the active model group's naming model for a short
/// session name and persist it. All failures are non-fatal — if naming fails
/// or the user has already renamed the session, the `New chat` default stays
/// in place.
pub(crate) async fn try_generate_session_name(
    session_id: &str,
    worktree_path: &str,
    prompt: &str,
    db_path: &std::path::Path,
    app: &AppHandle,
    ws_env: &WorkspaceEnv,
    naming_target: &NamingTarget,
) {
    let name = match agent::generate_session_name_with_target(
        prompt,
        worktree_path,
        Some(ws_env),
        naming_target,
    )
    .await
    {
        Ok(n) => n,
        Err(e) => {
            tracing::warn!(
                target: "claudette::chat",
                session_id = %session_id,
                harness = ?naming_target.runtime.harness,
                naming_model = naming_target.model.as_deref().unwrap_or("<default>"),
                error = %e,
                "auto-rename: generate_session_name failed",
            );
            return;
        }
    };

    let db = match Database::open(db_path) {
        Ok(db) => db,
        Err(_) => return,
    };

    // The helper only writes when `name_edited == 0`, so a concurrent user
    // rename between spawn and write is handled correctly — we become a no-op.
    if let Ok(true) = db.set_session_name_from_haiku(session_id, &name) {
        let payload = serde_json::json!({
            "session_id": session_id,
            "name": name,
        });
        let _ = app.emit("session-renamed", &payload);
    }
}
