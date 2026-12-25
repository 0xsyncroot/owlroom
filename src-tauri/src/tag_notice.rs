//! "Somebody mentions you in a session": a notice of the system, with sound,
//! while another app is in front. The window shows its own otherwise.

use std::sync::{Mutex, PoisonError};

use serde_json::Value;
use tauri::{AppHandle, Manager};

use owlroom::claude_sessions::team::{TAGGED_EVENT, TagsTold};
use owlroom::db::Database;
use owlroom::i18n::{t, t_args};

use crate::state::AppState;
use crate::tray::{self, NotificationEvent, Place};

/// For the event `name` of this or another machine.
pub(crate) fn follow(app: &AppHandle, name: &str, payload: &Value) {
    if name != TAGGED_EVENT || is_in_front(app) || is_told_already(app, payload) {
        return;
    }
    let (app, payload) = (app.clone(), payload.clone());
    // It reads settings, and waits for the sound in places.
    tauri::async_runtime::spawn_blocking(move || show(&app, &payload));
}

static TOLD: Mutex<Option<TagsTold>> = Mutex::new(None);

/// Whether the event `name` is a tag that this person was told of before.
pub(crate) fn is_repeated(name: &str, payload: &Value) -> bool {
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    name == TAGGED_EVENT && !told.get_or_insert_default().is_new(payload)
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

fn is_in_front(app: &AppHandle) -> bool {
    let window = app.get_webview_window("main");
    window.is_some_and(|window| window.is_focused().unwrap_or(false))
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
        ..Place::default()
    };
    tray::send_notification(app, place, &title, text, &sound.sound, sound.volume);
}
