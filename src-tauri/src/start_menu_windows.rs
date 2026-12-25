//! The app's entry in the Windows start menu.
//!
//! Windows 11 only puts a notice into the corner of the desktop for an app
//! with an entry that carries the app's id and the class for clicks. Without
//! one the notice goes to the notification centre, where nobody sees it.

use std::path::{Path, PathBuf};

use windows::Win32::Storage::EnhancedStorage::{
    PKEY_AppUserModel_ID, PKEY_AppUserModel_ToastActivatorCLSID,
};
use windows::Win32::System::Com::StructuredStorage::{InitPropVariantFromCLSID, PROPVARIANT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READWRITE,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
    SetCurrentProcessExplicitAppUserModelID, ShellLink,
};
use windows::core::{BSTR, GUID, HSTRING, Interface, Result};

/// What the entry says about the app.
pub(crate) struct Entry<'a> {
    pub name: &'a str,
    pub app_id: &'a str,
    pub clicks: &'a GUID,
}

/// Makes the taskbar treat the windows and the entry as one app. Before the
/// first window opens.
pub(crate) fn name_this_process(app_id: &str) -> Result<()> {
    // SAFETY: a plain call with a text that outlives it.
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(app_id)) }
}

/// Add the entry, or complete the one that an installer made. It keeps
/// opening the copy of the app that it opened before, while that is there.
/// COM has to be ready.
pub(crate) fn ensure(entry: &Entry<'_>, program: &Path) -> Result<()> {
    let file = programs()?.join(format!("{}.lnk", entry.name));
    let name = HSTRING::from(file.as_path());
    // SAFETY: COM is ready; every pointer lives as long as its call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let on_disk: IPersistFile = link.cast()?;
        let is_there = file.is_file() && on_disk.Load(&name, STGM_READWRITE).is_ok();
        let opens_an_app = is_there && target(&link).is_some_and(|target| target.is_file());
        let about: IPropertyStore = link.cast()?;
        if opens_an_app && id_of(&about).as_deref() == Some(entry.app_id) {
            return Ok(());
        }
        if !opens_an_app {
            let program = HSTRING::from(program);
            link.SetPath(&program)?;
            link.SetIconLocation(&program, 0)?;
        }
        about.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(entry.app_id))?;
        let clicks = InitPropVariantFromCLSID(entry.clicks)?;
        about.SetValue(&PKEY_AppUserModel_ToastActivatorCLSID, &clicks)?;
        about.Commit()?;
        on_disk.Save(&name, true)
    }
}

/// The person's own part of the start menu. A company may have moved it.
fn programs() -> Result<PathBuf> {
    // SAFETY: Windows gives a text that we free once, after reading it.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)?;
        let folder = PathBuf::from(path.to_hstring().to_os_string());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(folder)
    }
}

unsafe fn target(link: &IShellLinkW) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    // SAFETY: the buffer says how long it is, and it may leave out the rest.
    unsafe { link.GetPath(&mut path, std::ptr::null_mut(), 0).ok()? };
    let end = path.iter().position(|&c| c == 0)?;
    (end > 0).then(|| PathBuf::from(HSTRING::from_wide(&path[..end]).to_os_string()))
}

unsafe fn id_of(about: &IPropertyStore) -> Option<String> {
    // SAFETY: the store is alive.
    let id = unsafe { about.GetValue(&PKEY_AppUserModel_ID).ok()? };
    Some(BSTR::try_from(&id).ok()?.to_string())
}
