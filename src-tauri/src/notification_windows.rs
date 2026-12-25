//! Notices in the corner of the Windows desktop.
//!
//! Windows drops the notice of an app it doesn't know, without an error, or
//! only puts it into the notification centre. An installer makes an app known
//! with a shortcut; one that was only copied has to add it itself.
//!
//! A notice leaves the corner after a few seconds and stays in the
//! notification centre. Windows tells of a click there only to a COM class
//! that is registered for the name. It starts the app when none runs.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;

use tauri::{AppHandle, Emitter, Manager};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoIncrementMTAUsage, CoRegisterClassObject, IClassFactory,
    IClassFactory_Impl, REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Notifications::{
    INotificationActivationCallback, INotificationActivationCallback_Impl,
    NOTIFICATION_USER_INPUT_DATA,
};
use windows::core::{BOOL, GUID, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result, h, implement};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use crate::start_menu_windows::{self, Entry};
use crate::tray::Place;

/// Not the bundle identifier: Windows remembers a name that was once unknown
/// until the person signs in again.
const APP_ID: &str = "Owlroom";
/// The class that Windows calls after a click. Ours alone, never to change.
const CLICKS: GUID = GUID::from_u128(0xf9997764_048b_4880_b054_7fec122e8be7);
/// `build.rs` makes it.
const ICON: &[u8] = include_bytes!("../icons/128x128.png");

/// Before the first window opens.
pub(crate) fn name_this_process() {
    if let Err(e) = start_menu_windows::name_this_process(APP_ID) {
        tracing::warn!(target: "owlroom::notify", error = %e, "could not set the app's name");
    }
}

/// Once, at the start: a notice of an earlier run may still be there.
pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = register(&app) {
            tracing::warn!(target: "owlroom::notify", error = %e, "could not register for notices");
        }
        if let Err(e) = receive_clicks(app) {
            tracing::warn!(target: "owlroom::notify", error = %e, "clicks on notices won't arrive");
        }
        // Not for a build that is only tried out.
        if !cfg!(debug_assertions)
            && let Err(e) = add_to_start_menu()
        {
            tracing::warn!(target: "owlroom::notify", error = %e, "notices may not show in the corner");
        }
    });
}

/// Silent, because the app plays the sound that the person chose. A click
/// opens the session, or the workspace when no session is known.
pub(crate) fn send(place: Place<'_>, title: &str, body: &str) {
    let place = to_text(place);
    let (title, body) = (title.to_string(), body.to_string());
    // Showing one blocks for a moment.
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = show(&place, &title, &body) {
            tracing::warn!(target: "owlroom::notify", error = %e, "could not show a notice");
        }
    });
}

fn add_to_start_menu() -> Result<()> {
    let entry = Entry {
        name: APP_ID,
        app_id: APP_ID,
        clicks: &CLICKS,
    };
    start_menu_windows::ensure(&entry, &std::env::current_exe()?)
}

fn show(place: &str, title: &str, body: &str) -> Result<()> {
    let notice = ToastNotification::CreateToastNotification(&content(place, title, body)?)?;
    // The newest one of a session takes the place of the one before.
    if let Some((_, Some(session))) = from_text(place) {
        let tag: String = session.chars().take(64).collect();
        notice.SetTag(&HSTRING::from(tag))?;
    }
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&notice)
}

fn content(place: &str, title: &str, body: &str) -> Result<XmlDocument> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(h!(
        r#"<toast><visual><binding template="ToastGeneric"><text/><text/></binding></visual><audio silent="true"/></toast>"#
    ))?;
    xml.DocumentElement()?
        .SetAttribute(h!("launch"), &HSTRING::from(place))?;
    let lines = xml.GetElementsByTagName(h!("text"))?;
    lines.Item(0)?.SetInnerText(&HSTRING::from(title))?;
    lines.Item(1)?.SetInnerText(&HSTRING::from(body))?;
    Ok(xml)
}

/// What a notice is about, as Windows hands it back after a click.
fn to_text(place: Place<'_>) -> String {
    serde_json::to_string(&(place.workspace_id, place.session_id)).unwrap_or_default()
}

fn from_text(text: &str) -> Option<(String, Option<String>)> {
    serde_json::from_str(text).ok()
}

fn open(app: &AppHandle, place: &str) {
    crate::tray::show_and_focus(app);
    match from_text(place) {
        Some((workspace, Some(session))) => {
            let _ = app.emit("notice-open-session", [workspace, session]);
        }
        Some((workspace, None)) if !workspace.is_empty() => {
            let _ = app.emit("tray-select-workspace", workspace);
        }
        _ => {}
    }
}

static APP: OnceLock<AppHandle> = OnceLock::new();

#[implement(INotificationActivationCallback)]
struct Clicks;

impl INotificationActivationCallback_Impl for Clicks_Impl {
    fn Activate(
        &self,
        _app_id: &PCWSTR,
        place: &PCWSTR,
        _inputs: *const NOTIFICATION_USER_INPUT_DATA,
        _count: u32,
    ) -> Result<()> {
        // SAFETY: Windows passes a text that ends with a zero, or null.
        let place = match place.is_null() {
            true => String::new(),
            false => unsafe { place.to_string() }.unwrap_or_default(),
        };
        if let Some(app) = APP.get() {
            open(app, &place);
        }
        Ok(())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if iid.is_null() || object.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked above; COM promises that both can be used.
        unsafe { *object = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let clicks: INotificationActivationCallback = Clicks.into();
        // SAFETY: as above.
        unsafe { clicks.query(iid, object).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

fn receive_clicks(app: AppHandle) -> Result<()> {
    let _ = APP.set(app);
    let factory: IClassFactory = Factory.into();
    // SAFETY: plain calls. Neither is taken back: both last until the app ends.
    unsafe {
        CoIncrementMTAUsage()?;
        CoRegisterClassObject(&CLICKS, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)?;
    }
    Ok(())
}

fn register(app: &AppHandle) -> std::io::Result<()> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let class = format!("{{{CLICKS:?}}}");
    let starts = format!(r"Software\Classes\CLSID\{class}\LocalServer32");
    let program = format!("\"{}\"", std::env::current_exe()?.display());
    user.create_subkey(starts)?.0.set_value("", &program)?;

    let path = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
    let (key, _) = user.create_subkey(path)?;
    key.set_value("DisplayName", &APP_ID)?;
    key.set_value("CustomActivator", &class)?;
    key.set_value("IconUri", &icon(app)?.as_os_str())
}

/// Windows reads the picture from a file.
fn icon(app: &AppHandle) -> std::io::Result<PathBuf> {
    let folder = app.path().app_local_data_dir();
    let folder = folder.map_err(std::io::Error::other)?;
    let file = folder.join("notice-icon.png");
    if std::fs::read(&file).is_ok_and(|old| old == ICON) {
        return Ok(file);
    }
    std::fs::create_dir_all(&folder)?;
    std::fs::write(&file, ICON)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_brings_back_the_place() {
        let place = Place {
            workspace_id: "w\"1<",
            session_id: Some("s&2"),
            ..Place::default()
        };
        let session = Some("s&2".to_string());
        assert_eq!(from_text(&to_text(place)), Some(("w\"1<".into(), session)));
        assert_eq!(from_text(&to_text("w".into())), Some(("w".into(), None)));
        assert_eq!(from_text(""), None);
    }

    #[test]
    fn a_notice_holds_any_text() {
        let xml = content(r#"["w","s"]"#, "Mai <BA> tagged you", "a & b").unwrap();
        let text = xml.GetXml().unwrap().to_string_lossy();
        assert!(text.contains("Mai &lt;BA&gt; tagged you"), "{text}");
        assert!(text.contains("a &amp; b"), "{text}");
    }
}
