//! The colour of the window before the page has drawn anything: the one the
//! page had last, so that the app doesn't open white and then change.

use owlroom::db::Database;
use tauri::{AppHandle, Manager, State, WebviewWindow, window::Color};

use crate::state::AppState;

const KEY: &str = "window:background";

/// `#rrggbb`.
fn parse(color: &str) -> Option<Color> {
    let digits = color.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    let part = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some(Color(part(0)?, part(2)?, part(4)?, 255))
}

fn paint(window: &WebviewWindow, color: Color) {
    // Its window lets the desktop shine through there.
    if cfg!(target_os = "macos") {
        return;
    }
    if let Err(e) = window.set_background_color(Some(color)) {
        tracing::warn!(target: "owlroom::ui", error = %e, "could not colour the window");
    }
}

/// Before the window is shown.
pub(crate) fn restore(window: &WebviewWindow, db: Option<&Database>) {
    let saved = db.and_then(|db| db.get_app_setting(KEY).ok().flatten());
    if let Some(color) = saved.as_deref().and_then(parse) {
        paint(window, color);
    }
}

/// The page has another background now.
#[tauri::command]
pub async fn set_window_background(
    app: AppHandle,
    state: State<'_, AppState>,
    color: String,
) -> Result<(), String> {
    let parsed = parse(&color).ok_or("Not a colour")?;
    let db = Database::open(&state.db_path).map_err(|e| e.to_string())?;
    if db.get_app_setting(KEY).ok().flatten().as_ref() == Some(&color) {
        return Ok(());
    }
    if let Some(window) = app.get_webview_window("main") {
        paint(&window, parsed);
    }
    db.set_app_setting(KEY, &color).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_six_digits() {
        assert_eq!(parse("#1c1815"), Some(Color(28, 24, 21, 255)));
        for wrong in ["", "#fff", "1c1815", "#1c18zz", "#1c181é", "rgb(1, 2, 3)"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
