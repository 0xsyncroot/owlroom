//! While nobody sees the window, WebView2 gives back memory that it can do
//! without. It keeps running, so nothing is missed; it is only slower.

use tauri::{Manager, Window};

/// After the window changed: is there anything to see?
pub fn follow(window: &Window) {
    if window.label() != "main" {
        return;
    }
    let is_hidden = !window.is_visible().unwrap_or(true) || window.is_minimized().unwrap_or(false);
    set(window.app_handle(), is_hidden);
}

/// Call with `false` before the window is shown again.
#[cfg(not(windows))]
pub fn set(_: &tauri::AppHandle, _low: bool) {}

#[cfg(windows)]
pub fn set(app: &tauri::AppHandle, low: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static IS_LOW: AtomicBool = AtomicBool::new(false);
    if IS_LOW.swap(low, Ordering::SeqCst) == low {
        return;
    }
    let Some(webview) = app.get_webview_window("main") else {
        return;
    };
    let _ = webview.with_webview(move |webview| {
        if let Err(e) = set_level(&webview.controller(), low) {
            // Too old for it.
            tracing::debug!(target: "claudette::ui", "memory level: {}", e.code());
        }
    });
}

#[cfg(windows)]
fn set_level(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    low: bool,
) -> windows::core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows::core::Interface;
    let level = match low {
        true => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        false => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    // SAFETY: COM calls on the thread that owns the webview, where
    // `with_webview` runs its closure.
    unsafe {
        let webview: ICoreWebView2_19 = controller.CoreWebView2()?.cast()?;
        webview.SetMemoryUsageTargetLevel(level)
    }
}
