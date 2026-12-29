//! A box of Windows itself, for what has to be said before there is a window.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDOK, IDRETRY, MB_OKCANCEL, MB_RETRYCANCEL, MB_SETFOREGROUND, MB_SYSTEMMODAL, MESSAGEBOX_STYLE,
    MessageBoxW,
};

/// Asks with OK and Cancel. True for OK.
pub fn confirm(title: &str, text: &str, icon: MESSAGEBOX_STYLE) -> bool {
    show(title, text, MB_OKCANCEL | icon) == IDOK
}

/// Asks with Retry and Cancel. True for Retry.
pub fn retry(title: &str, text: &str, icon: MESSAGEBOX_STYLE) -> bool {
    show(title, text, MB_RETRYCANCEL | icon) == IDRETRY
}

fn show(title: &str, text: &str, style: MESSAGEBOX_STYLE) -> i32 {
    let title = to_wide(title);
    let text = to_wide(text);
    // SAFETY: MessageBoxW with null hWnd is always safe; the pointers are
    // to local, NUL-terminated UTF-16 buffers that outlive the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            style | MB_SYSTEMMODAL | MB_SETFOREGROUND,
        )
    }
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
}
