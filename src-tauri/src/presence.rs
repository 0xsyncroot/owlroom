//! Whether the person is at this computer, for the people they work with.

use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

use owlroom::claude_sessions::LOCAL_VIEWER;

use crate::remote::RemoteConnectionManager;
use crate::state::AppState;

/// Nobody touched the computer for this long: they stepped away.
const STEPPED_AWAY: Duration = Duration::from_secs(5 * 60);
/// Asking costs nothing, and whoever is back shows it soon.
const LOOK_EVERY: Duration = Duration::from_secs(10);

static LOOK: Notify = Notify::const_new();

/// The window came to the front, or went to the tray.
pub(crate) fn look_now() {
    LOOK.notify_one();
}

/// Tell the others, for as long as the app runs.
pub(crate) fn follow(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut in_front = Instant::now();
        loop {
            let _ = tokio::time::timeout(LOOK_EVERY, LOOK.notified()).await;
            let window = app.get_webview_window("main");
            let window = window.as_ref();
            // One that can't be asked is no reason to say somebody left.
            let is_open = window.is_some_and(|window| window.is_visible().unwrap_or(true));
            if window.is_some_and(|window| window.is_focused().unwrap_or(true)) {
                in_front = Instant::now();
            }
            let untouched = untouched().unwrap_or_else(|| in_front.elapsed());
            let is_idle = !is_open || untouched >= STEPPED_AWAY;
            let state = app.state::<AppState>();
            state.claude_sessions.person_idle(LOCAL_VIEWER, is_idle);
            let machines = app.state::<RemoteConnectionManager>();
            machines.say_idle(is_idle).await;
        }
    });
}

/// How long nobody has used the mouse or the keyboard, in any app. `None`
/// where that is unknown: then only this app's own window counts.
#[cfg(windows)]
fn untouched() -> Option<Duration> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `last` lives through the call and says its own size.
    let is_known = unsafe { GetLastInputInfo(&mut last) } != 0;
    // SAFETY: takes nothing. Both count milliseconds since the start and begin
    // again after 49 days.
    let now = unsafe { GetTickCount() };
    is_known.then(|| Duration::from_millis(now.wrapping_sub(last.dwTime).into()))
}

/// Reads a number that the system keeps. It needs no permission, and asks for
/// none.
#[cfg(target_os = "macos")]
fn untouched() -> Option<Duration> {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
    }
    const COMBINED_SESSION: i32 = 0;
    const ANY_INPUT: u32 = u32::MAX;
    // SAFETY: two plain numbers in, one out.
    let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(COMBINED_SESSION, ANY_INPUT) };
    Duration::try_from_secs_f64(seconds).ok()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn untouched() -> Option<Duration> {
    None
}
