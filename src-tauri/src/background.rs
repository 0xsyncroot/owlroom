//! Whether the app goes on when its window is closed.

use tauri::{AppHandle, Manager};

use owlroom::db::Database;
use owlroom::i18n::t;

use crate::remote::RemoteConnectionManager;
use crate::state::AppState;
use crate::tray::{self, Place};

const TOLD: &str = "background_told";

/// Somebody needs it: people and agents here, see [`tray::is_needed`], the team
/// on another machine, which tags the person at this one, or a scheduled task,
/// which runs only while the app does.
pub(crate) fn is_needed(app: &AppHandle) -> bool {
    tray::is_needed(&app.state::<AppState>()) || is_in_a_team(app) || has_a_task(app)
}

fn has_a_task(app: &AppHandle) -> bool {
    Database::open(&app.state::<AppState>().db_path)
        .and_then(|db| db.next_agent_schedule_fire_at())
        .is_ok_and(|next| next.is_some())
}

/// Also while the other machine can't be reached: the app tries again until
/// the person disconnects.
fn is_in_a_team(app: &AppHandle) -> bool {
    let connected = app.state::<RemoteConnectionManager>();
    if connected
        .connections
        .try_read()
        .is_ok_and(|c| !c.is_empty())
    {
        return true;
    }
    let saved = Database::open(&app.state::<AppState>().db_path)
        .and_then(|db| db.list_remote_connections());
    saved.is_ok_and(|saved| saved.iter().any(|one| one.auto_connect))
}

/// The first time only: a window that closes looks like the end of the app.
pub(crate) fn say_that_it_goes_on(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(db) = Database::open(&app.state::<AppState>().db_path) else {
            return;
        };
        if !matches!(db.get_app_setting(TOLD), Ok(None))
            || db.set_app_setting(TOLD, "true").is_err()
        {
            return;
        }
        let locale = tray::locale_from_db(&db);
        let title = t(locale, "notification_background_title");
        let text = t(locale, "notification_background");
        tray::send_notification(&app, Place::default(), &title, &text, "None", 0.0);
    });
}
