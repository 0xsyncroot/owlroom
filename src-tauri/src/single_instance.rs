//! One app for one data folder. The window can be hidden while Claude works
//! (see `CloseRequested` in `main.rs`), and a person who starts the app again
//! then wants that window, not a second app on the same sessions.
//!
//! The first app listens on a local socket (Windows: a named pipe) that is
//! named after its data folder. A later one asks there for the window, and
//! ends when it was shown. Debug builds may run side by side.
//!
//! An app that was replaced by a newer one can still run without a window, and
//! would answer for it: then the later one says so instead of ending without a
//! word.

use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};
use tauri::{AppHandle, Manager};

/// How long to wait for an app that is ending: it stops its sessions first.
const PATIENCE: Duration = Duration::from_secs(15);
const SHOWN: &str = "shown";

static APP: OnceLock<AppHandle> = OnceLock::new();

/// Whether another app has this data folder. Its window is in front then, and
/// this process has nothing left to do.
pub fn shown_by_another(data_dir: &Path) -> bool {
    if cfg!(debug_assertions) {
        return false;
    }
    let_others_come_to_the_front();
    let address = address(data_dir);
    while another_answers(&address, PATIENCE, show) {
        let this = env!("CARGO_PKG_VERSION");
        match crate::app_info::running_version() {
            Some(running) if is_older(&running, this) => {
                tracing::warn!(target: "owlroom::startup", running, this, "an older app is still open");
                if !ask_to_quit(&running, this) {
                    return true;
                }
            }
            _ => return true,
        }
    }
    false
}

fn is_older(running: &str, this: &str) -> bool {
    let parts = |version: &str| -> Option<Vec<u32>> {
        let plain = version.split(['-', '+']).next()?;
        plain.split('.').map(|n| n.parse().ok()).collect()
    };
    match (parts(running), parts(this)) {
        (Some(running), Some(this)) => running < this,
        _ => false,
    }
}

/// True when the person wants to go on, because the older one was quit.
fn ask_to_quit(running: &str, this: &str) -> bool {
    let text = format!(
        "Owlroom {running} is still open, so Owlroom {this} cannot start.\n\n\
        Quit the old one first: right-click its icon next to the clock and choose Quit. \
        Then click Retry."
    );
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION;
        crate::message_box::retry("Owlroom", &text, MB_ICONINFORMATION)
    }
    #[cfg(not(windows))]
    {
        eprintln!("{text}");
        false
    }
}

/// From now on the window can be shown.
pub fn ready(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// `false` while the app is ending: whoever asks has to wait and start.
fn show() -> bool {
    if crate::state::APP_SHUTTING_DOWN.load(Ordering::SeqCst) {
        return false;
    }
    let Some(app) = APP.get() else {
        return true; // still starting, the window comes by itself
    };
    if app.get_webview_window("main").is_none() {
        return false;
    }
    crate::tray::show_and_focus(app);
    true
}

fn another_answers(
    address: &str,
    patience: Duration,
    show: impl Fn() -> bool + Clone + Send + 'static,
) -> bool {
    let until = Instant::now() + patience;
    loop {
        let asked = ask(address);
        if matches!(asked, Ok(true)) {
            return true;
        }
        match listen(address, asked.is_err(), show.clone()) {
            Ok(()) => return false,
            Err(e) if Instant::now() >= until => {
                tracing::warn!(target: "owlroom::startup", error = %e, "cannot tell whether another app is open");
                return false;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn ask(address: &str) -> io::Result<bool> {
    let mut answer = String::new();
    BufReader::new(Stream::connect(name(address)?)?).read_line(&mut answer)?;
    Ok(answer.trim_end() == SHOWN)
}

/// `nobody`: no one listens there, so a file with that name is a leftover.
fn listen(address: &str, nobody: bool, show: impl Fn() -> bool + Send + 'static) -> io::Result<()> {
    if cfg!(unix) && nobody {
        let _ = std::fs::remove_file(address);
    }
    let listener = ListenerOptions::new().name(name(address)?).create_sync()?;
    std::thread::Builder::new()
        .name("single-instance".into())
        .spawn(move || {
            for asking in listener.incoming() {
                match asking {
                    Ok(mut asking) if show() => {
                        let _ = writeln!(asking, "{SHOWN}");
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        })?;
    Ok(())
}

#[cfg(unix)]
fn address(data_dir: &Path) -> String {
    data_dir.join("app.sock").to_string_lossy().into_owned()
}

#[cfg(unix)]
fn name(address: &str) -> io::Result<Name<'_>> {
    address.to_fs_name::<interprocess::local_socket::GenericFilePath>()
}

/// The name of a pipe has no backslash and at most 256 characters.
#[cfg(windows)]
fn address(data_dir: &Path) -> String {
    let path = data_dir.to_string_lossy().to_lowercase();
    let plain = path.replace(|c: char| !c.is_alphanumeric(), "-");
    let skip = plain.chars().count().saturating_sub(200);
    // Coclaude answers here for a folder that both can have open: only one
    // app may use a database.
    let app = if owlroom::old_names::is_old_data_dir(data_dir) {
        "coclaude"
    } else {
        "owlroom"
    };
    format!("{app}-{}", plain.chars().skip(skip).collect::<String>())
}

#[cfg(windows)]
fn name(address: &str) -> io::Result<Name<'_>> {
    address.to_ns_name::<interprocess::local_socket::GenericNamespaced>()
}

/// Windows lets only the process that the person started give the front away.
fn let_others_come_to_the_front() {
    #[cfg(windows)]
    // SAFETY: takes a number and touches no memory of ours.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
        AllowSetForegroundWindow(ASFW_ANY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    const SHORT: Duration = Duration::from_millis(300);

    #[test]
    fn a_second_start_shows_the_first_window() {
        let folder = tempfile::tempdir().unwrap();
        let address = address(folder.path());
        let shown = Arc::new(AtomicUsize::new(0));
        let count = shown.clone();
        let show = move || {
            count.fetch_add(1, Ordering::SeqCst);
            true
        };
        assert!(!another_answers(&address, SHORT, show.clone()));
        assert!(another_answers(&address, SHORT, show.clone()));
        assert!(another_answers(&address, SHORT, show));
        assert_eq!(shown.load(Ordering::SeqCst), 2);

        // Another data folder is another app.
        let other = tempfile::tempdir().unwrap();
        assert!(!another_answers(
            &super::address(other.path()),
            SHORT,
            || true
        ));
    }

    #[test]
    fn only_an_older_app_is_in_the_way() {
        for (running, this) in [("0.3.3", "0.3.4"), ("0.3.9", "0.3.10"), ("0.9.9", "1.0.0")] {
            assert!(is_older(running, this), "{running} {this}");
            assert!(!is_older(this, running), "{this} {running}");
        }
        assert!(!is_older("0.3.4", "0.3.4"));
        assert!(!is_older("0.3.4-dev", "0.3.4"));
        assert!(!is_older("what", "0.3.4"));
    }

    #[test]
    fn an_app_that_is_ending_shows_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let address = address(folder.path());
        let ending = Arc::new(AtomicBool::new(true));
        let is_ending = ending.clone();
        assert!(!another_answers(&address, SHORT, move || {
            !is_ending.load(Ordering::SeqCst)
        }));
        let started = Instant::now();
        assert!(!another_answers(&address, SHORT, || true));
        assert!(started.elapsed() >= SHORT, "it waits for the name");
        ending.store(false, Ordering::SeqCst);
        assert!(another_answers(&address, SHORT, || true));
    }

    #[cfg(unix)]
    #[test]
    fn a_leftover_of_a_crash_is_no_app() {
        let folder = tempfile::tempdir().unwrap();
        let address = address(folder.path());
        drop(std::os::unix::net::UnixListener::bind(&address).unwrap());
        assert!(Path::new(&address).exists());
        assert!(!another_answers(&address, SHORT, || true));
        assert!(another_answers(&address, SHORT, || true));
    }
}
