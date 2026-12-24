//! "Somebody mentions you in a session": a notice of the system, with sound,
//! while the window is hidden. The window shows its own otherwise.

use serde_json::Value;
use tauri::{AppHandle, Manager};

use claudette::claude_sessions::team::TAGGED_EVENT;
use claudette::db::Database;
use claudette::i18n::{t, t_args};

use crate::state::AppState;
use crate::tray::{self, NotificationEvent, Place};

/// For the event `name` of this or another machine.
pub(crate) fn follow(app: &AppHandle, name: &str, payload: &Value) {
    if name != TAGGED_EVENT || is_visible(app) || is_told_already(app, payload) {
        return;
    }
    let (app, payload) = (app.clone(), payload.clone());
    // It reads settings, and waits for the sound in places.
    tauri::async_runtime::spawn_blocking(move || show(&app, &payload));
}

/// What Claude asks here, and that it is done, has a notice of its own. Not so
/// when a session that a lead opened is done.
fn is_told_already(app: &AppHandle, payload: &Value) -> bool {
    if !payload["by"].is_null() || !payload["remote_connection_id"].is_null() {
        return false;
    }
    let id = payload["chat_session_id"].as_str().unwrap_or_default();
    let session = app.state::<AppState>().claude_sessions.get(id);
    session.is_some_and(|session| session.parent_session_id.is_none())
}

fn is_visible(app: &AppHandle) -> bool {
    let window = app.get_webview_window("main");
    window.is_some_and(|window| {
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
    })
}

fn show(app: &AppHandle, payload: &Value) {
    let state = app.state::<AppState>();
    let Ok(db) = Database::open(&state.db_path) else {
        return;
    };
    let locale = tray::locale_from_db(&db);
    let title = match payload["by"]["name"].as_str() {
        Some(name) => t_args(locale, "notification_tagged_by", &[("name", name)]),
        None => t(locale, "notification_tagged_by_claude"),
    };
    let sound = tray::resolve_notification(&db, &state.cesp_playback, NotificationEvent::Ask);
    let text = payload["text"].as_str().unwrap_or_default();
    let place = Place {
        workspace_id: payload["workspace_id"].as_str().unwrap_or_default(),
        session_id: payload["chat_session_id"].as_str(),
        name: None,
    };
    tray::send_notification(app, place, &title, text, &sound.sound, sound.volume);
}
