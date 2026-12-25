//! The page runs in processes of WebView2. When they crash, or something ends
//! them, the window stays black for ever, although Claude's sessions go on in
//! this process. So the page is loaded again, in a new window when there is
//! nothing left that could load it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, WebviewWindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, ICoreWebView2Controller,
};
use webview2_com::ProcessFailedEventHandler;

const LOG: &str = "owlroom::ui";
const MAIN: &str = "main";
/// A page that keeps failing is not loaded over and over without a break.
const TRIES_AT_ONCE: usize = 3;
const FORGET_TRIES_AFTER: Duration = Duration::from_secs(60);
const BREAK: Duration = Duration::from_secs(30);

/// The old window is gone, the new one isn't there yet.
static REOPENING: AtomicBool = AtomicBool::new(false);
static TRIES: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

/// The app must not end because its only window closed.
pub(crate) fn is_reopening() -> bool {
    REOPENING.load(Ordering::SeqCst)
}

/// For the main window, each time it was made.
pub(crate) fn watch(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    let app = app.clone();
    let _ = window.with_webview(move |webview| {
        if let Err(e) = follow(&webview.controller(), app) {
            tracing::warn!(target: LOG, error = %e, "a failed page won't be loaded again");
        }
    });
}

fn follow(controller: &ICoreWebView2Controller, app: AppHandle) -> windows::core::Result<()> {
    let failed = ProcessFailedEventHandler::create(Box::new(move |_, event| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(event) = event {
            // SAFETY: a COM call on the thread that owns the webview.
            unsafe { event.ProcessFailedKind(&mut kind)? };
        }
        tracing::warn!(target: LOG, kind = kind.0, "a process of the page ended");
        // WebView2 itself takes care of the other ones.
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                tauri::async_runtime::spawn(reopen(app.clone()));
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
                tauri::async_runtime::spawn(reload(app.clone()));
            }
            _ => {}
        }
        Ok(())
    }));
    // SAFETY: as above. The handler lives as long as the webview.
    unsafe {
        controller
            .CoreWebView2()?
            .add_ProcessFailed(&failed, &mut 0)
    }
}

async fn reload(app: AppHandle) {
    tokio::time::sleep(pause(&TRIES, Instant::now())).await;
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    let _ = window.with_webview(|webview| {
        // SAFETY: COM calls on the thread that owns the webview.
        let done = unsafe { (webview.controller().CoreWebView2()).and_then(|page| page.Reload()) };
        if let Err(e) = done {
            tracing::warn!(target: LOG, error = %e, "could not load the page again");
        }
    });
}

async fn reopen(app: AppHandle) {
    if REOPENING.swap(true, Ordering::SeqCst) {
        return;
    }
    let was = app.get_webview_window(MAIN).map(|window| {
        (
            window.is_visible().unwrap_or(true),
            window.is_minimized().unwrap_or(false),
            window.is_focused().unwrap_or(false),
        )
    });
    let (visible, minimized, focused) = was.unwrap_or((true, false, true));
    loop {
        tokio::time::sleep(pause(&TRIES, Instant::now())).await;
        if crate::state::APP_SHUTTING_DOWN.load(Ordering::SeqCst) {
            return;
        }
        match new_window(&app).await {
            Ok(()) => break,
            Err(e) => tracing::error!(target: LOG, error = %e, "could not open the window again"),
        }
    }
    crate::window_state::restore_main_window(&app, visible, focused && !minimized);
    if minimized && let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.minimize();
    }
    crate::webview_memory::start_over(&app, !visible || minimized);
    watch(&app);
    REOPENING.store(false, Ordering::SeqCst);
    tracing::info!(target: LOG, visible, minimized, "opened the window again");
}

/// With the name of the old one, so that has to be gone first.
async fn new_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(old) = app.get_webview_window(MAIN) {
        old.destroy()?;
    }
    for _ in 0..250 {
        if app.get_webview_window(MAIN).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let config = app.config().app.windows.first().cloned();
    WebviewWindowBuilder::from_config(app, &config.unwrap_or_default())?.build()?;
    Ok(())
}

/// How long to wait before trying (again).
fn pause(tries: &Mutex<Vec<Instant>>, now: Instant) -> Duration {
    let mut tries = tries.lock().unwrap_or_else(PoisonError::into_inner);
    tries.retain(|&at| now.duration_since(at) < FORGET_TRIES_AFTER);
    tries.push(now);
    match tries.len() > TRIES_AT_ONCE {
        true => BREAK,
        false => Duration::ZERO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_keeps_failing_gets_a_break() {
        let (tries, start) = (Mutex::default(), Instant::now());
        for _ in 0..TRIES_AT_ONCE {
            assert_eq!(pause(&tries, start), Duration::ZERO);
        }
        assert_eq!(pause(&tries, start), BREAK);
        assert_eq!(pause(&tries, start + FORGET_TRIES_AFTER), Duration::ZERO);
    }
}
