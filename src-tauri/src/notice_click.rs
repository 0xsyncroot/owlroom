//! What a click on a notice opens. The click may be what starts the app, so
//! the place waits here until the window asks for it.

use std::sync::{Mutex, PoisonError};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Clicked {
    workspace_id: String,
    chat_session_id: String,
}

static CLICKED: Mutex<Option<Clicked>> = Mutex::new(None);

#[cfg(any(windows, test))]
fn keep(workspace_id: String, chat_session_id: String) {
    let clicked = Clicked {
        workspace_id,
        chat_session_id,
    };
    *CLICKED.lock().unwrap_or_else(PoisonError::into_inner) = Some(clicked);
}

#[cfg(windows)]
pub(crate) fn open(app: &tauri::AppHandle, workspace_id: String, chat_session_id: String) {
    use tauri::Emitter;
    keep(workspace_id, chat_session_id);
    let _ = app.emit("notice-clicked", ());
}

/// Each click is answered once.
#[tauri::command]
pub fn take_clicked_notice() -> Option<Clicked> {
    let mut clicked = CLICKED.lock().unwrap_or_else(PoisonError::into_inner);
    clicked.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_waits_for_the_window_and_is_answered_once() {
        keep("w1".into(), "s1".into());
        keep("w2".into(), "s2".into());
        let clicked = serde_json::to_value(take_clicked_notice()).unwrap();
        let latest = serde_json::json!({"workspace_id": "w2", "chat_session_id": "s2"});
        assert_eq!(clicked, latest);
        assert_eq!(take_clicked_notice(), None);
    }
}
