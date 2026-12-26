//! How Claude sessions of this machine sign in, for the window of this
//! machine only: none of these has a rule in `remote_gate`, so a paired
//! machine can neither see nor change it. The key goes in, never out.

use owlroom::claude_sign_in::{Outcome, Saving, Status, Store};
use tauri::{AppHandle, Emitter, State};

use crate::state::AppState;

/// Payload: [`Status`].
const CHANGED: &str = "claude-sign-in-changed";

fn changed(app: &AppHandle, status: &Status) {
    let _ = app.emit(CHANGED, status);
}

#[tauri::command]
pub fn get_claude_sign_in() -> Status {
    Store::here().status()
}

/// Try the key at its address and save it unless it is refused there.
/// `turn_on` also makes new sessions use it.
#[tauri::command]
pub async fn save_claude_api_key(
    app: AppHandle,
    key: String,
    base_url: String,
    turn_on: bool,
) -> Result<Saving, String> {
    let saving = Store::here().save(&key, &base_url, turn_on).await?;
    // Nothing else is saved, and nobody's session has to hear of it.
    if saving.outcome == Outcome::Saved {
        changed(&app, &saving.status);
    }
    Ok(saving)
}

#[tauri::command]
pub fn use_claude_api_key(app: AppHandle, on: bool) -> Result<Status, String> {
    let status = Store::here().use_key(on)?;
    changed(&app, &status);
    Ok(status)
}

#[tauri::command]
pub fn remove_claude_api_key(app: AppHandle) -> Result<Status, String> {
    let status = Store::here().remove()?;
    changed(&app, &status);
    Ok(status)
}

/// The next start of this session shows Claude's own sign-in.
#[tauri::command]
pub fn use_claude_terminal(state: State<'_, AppState>, chat_session_id: String) {
    state.claude_launches.use_terminal(&chat_session_id);
}

/// Whether this session finds somebody signed in, or without one, whether
/// Claude Code does. `None` when nobody can say.
#[tauri::command]
pub async fn is_claude_signed_in(
    app: AppHandle,
    chat_session_id: Option<String>,
) -> Result<Option<bool>, String> {
    match chat_session_id {
        Some(id) => crate::claude_host::is_signed_in(&app, &id).await,
        None => Ok(owlroom::claude_sign_in::is_signed_in_here().await),
    }
}

#[cfg(test)]
mod tests {
    use crate::remote_gate::{event_rule, method_rule};

    #[test]
    fn a_paired_machine_has_no_part_in_it() {
        for method in [
            "get_claude_sign_in",
            "save_claude_api_key",
            "use_claude_api_key",
            "remove_claude_api_key",
            "use_claude_terminal",
            "is_claude_signed_in",
        ] {
            assert_eq!(method_rule(method), None, "{method}");
        }
        assert!(event_rule(super::CHANGED).is_none());
    }
}
