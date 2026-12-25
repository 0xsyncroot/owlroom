//! Pre-webview probe for the Microsoft Edge WebView2 Runtime.
//!
//! Owlroom is a Tauri app that renders its UI in an embedded WebView2
//! surface. On Windows, if the runtime isn't installed, Tauri's internal
//! initialization fails with a generic "Could not find the WebView2 Runtime"
//! system dialog and the process exits — the user has no path forward.
//!
//! This module probes the well-known Evergreen Runtime registry keys *before*
//! Tauri starts. If the runtime is missing, we ask with a native `MessageBoxW`
//! (no webview required). The Windows download for computers without internet
//! brings Microsoft's installer with it (see `release.yml`): then we run that
//! and go on. Otherwise a button opens Microsoft's download page, and we exit
//! cleanly so the shell doesn't surface a crash.
//!
//! No-op on non-Windows targets.

#[cfg(any(windows, test))]
use std::path::{Path, PathBuf};

/// Where `release.yml` puts Microsoft's installer, next to `Owlroom.exe`.
#[cfg(any(windows, test))]
const BUNDLED_INSTALLER: [&str; 2] = ["webview2", "MicrosoftEdgeWebView2RuntimeInstallerX64.exe"];

#[cfg(any(windows, test))]
fn bundled_installer(app: &Path) -> Option<PathBuf> {
    let mut path = app.parent()?.to_path_buf();
    path.extend(BUNDLED_INSTALLER);
    path.is_file().then_some(path)
}

/// Run the WebView2 probe. On Windows, installs a missing runtime when its
/// installer came with the app, and otherwise exits the process with a native
/// error dialog. No-op elsewhere.
pub fn ensure_installed() {
    #[cfg(windows)]
    imp::ensure_installed();
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_ICONERROR, MB_ICONINFORMATION, MB_OKCANCEL, MB_SETFOREGROUND, MB_SYSTEMMODAL,
        MESSAGEBOX_STYLE, MessageBoxW,
    };
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    /// Evergreen WebView2 Runtime app ID, per Microsoft's distribution docs.
    const EVERGREEN_GUID: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

    const DOWNLOAD_URL: &str = "https://developer.microsoft.com/en-us/microsoft-edge/webview2/";

    pub fn ensure_installed() {
        if is_runtime_installed() {
            return;
        }
        let app = std::env::current_exe().ok();
        if let Some(installer) = app.as_deref().and_then(super::bundled_installer) {
            if !ask(
                "Owlroom needs Microsoft's WebView2 Runtime, which isn't installed on this \
                system. Its installer came with Owlroom.\n\n\
                Click OK to install it now. This takes a minute or two and needs no internet. \
                Owlroom opens when it is done.\n\n\
                Click Cancel to quit.",
                MB_ICONINFORMATION,
            ) {
                std::process::exit(1);
            }
            install(&installer);
            if is_runtime_installed() {
                return;
            }
        }
        show_missing_dialog_and_exit();
    }

    /// Runs Microsoft's installer with its own window and waits for it. It
    /// installs for this user only, and for everybody when Owlroom runs as
    /// administrator. The registry tells whether it worked.
    fn install(installer: &Path) {
        match owlroom::process::std_command(installer)
            .arg("/install")
            .status()
        {
            Ok(status) => tracing::info!(%status, "the WebView2 installer is done"),
            Err(error) => tracing::error!(%error, "could not start the WebView2 installer"),
        }
    }

    /// Check the three registry locations where the Evergreen Runtime stamps
    /// its product version. Any populated `pv != "0.0.0.0"` means the runtime
    /// is registered on this machine.
    ///
    /// Note: this does not detect the edge case where the runtime is installed
    /// for a different user only. In that case Tauri/wry will still surface
    /// its own system dialog — see follow-up issue for a more thorough probe.
    fn is_runtime_installed() -> bool {
        let hklm_paths = [
            format!(r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{EVERGREEN_GUID}"),
            format!(r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{EVERGREEN_GUID}"),
        ];
        let hkcu_path = format!(r"Software\Microsoft\EdgeUpdate\Clients\{EVERGREEN_GUID}");

        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        for path in &hklm_paths {
            if has_valid_pv(&hklm, path) {
                return true;
            }
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        has_valid_pv(&hkcu, &hkcu_path)
    }

    /// Returns `true` iff `hive\path` exists and has a non-empty `pv` value
    /// that isn't the placeholder `"0.0.0.0"` EdgeUpdate stamps when it
    /// hasn't finished registering a runtime.
    fn has_valid_pv(hive: &RegKey, path: &str) -> bool {
        let Ok(key) = hive.open_subkey(path) else {
            return false;
        };
        let Ok(pv) = key.get_value::<String, _>("pv") else {
            return false;
        };
        !pv.is_empty() && pv != "0.0.0.0"
    }

    fn show_missing_dialog_and_exit() -> ! {
        if ask(
            "Owlroom needs the Microsoft Edge WebView2 Runtime, which isn't installed \
            on this system.\n\n\
            Click OK to open Microsoft's download page. After installing the \
            Evergreen Runtime, relaunch Owlroom.\n\n\
            No internet on this computer? Use the Owlroom download with \"offline\" in its \
            name.\n\n\
            Click Cancel to quit.",
            MB_ICONERROR,
        ) {
            let _ = owlroom::process::std_command("cmd")
                .args(["/C", "start", "", DOWNLOAD_URL])
                .spawn();
        }
        std::process::exit(1);
    }

    /// Asks with OK and Cancel. True for OK.
    fn ask(text: &str, icon: MESSAGEBOX_STYLE) -> bool {
        let title = to_wide("Owlroom — WebView2 Runtime required");
        let body = to_wide(text);
        // SAFETY: MessageBoxW with null hWnd is always safe; the pointers are
        // to local, NUL-terminated UTF-16 buffers that outlive the call.
        let result = unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                MB_OKCANCEL | icon | MB_SYSTEMMODAL | MB_SETFOREGROUND,
            )
        };
        result == IDOK
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn to_wide_is_nul_terminated() {
            let w = to_wide("abc");
            assert_eq!(w, vec![b'a' as u16, b'b' as u16, b'c' as u16, 0]);
        }

        #[test]
        fn evergreen_guid_is_well_formed() {
            // Microsoft-documented runtime app ID — guard against typos that
            // would make `is_runtime_installed` silently always-false.
            assert_eq!(EVERGREEN_GUID.len(), 38);
            assert!(EVERGREEN_GUID.starts_with('{'));
            assert!(EVERGREEN_GUID.ends_with('}'));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_installer_only_when_it_came_with_the_app() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("Owlroom.exe");
        assert_eq!(bundled_installer(&app), None);

        let installer = folder
            .path()
            .join("webview2")
            .join("MicrosoftEdgeWebView2RuntimeInstallerX64.exe");
        std::fs::create_dir(installer.parent().unwrap()).unwrap();
        std::fs::write(&installer, "").unwrap();
        assert_eq!(bundled_installer(&app), Some(installer));
    }

    /// The release puts the installer where the app looks for it.
    #[test]
    fn the_release_uses_the_same_place() {
        let release = include_str!("../../.github/workflows/release.yml");
        assert!(release.contains(&format!("Owlroom/{}", BUNDLED_INSTALLER.join("/"))));
    }
}
