//! Windows gives a program one command line of limited length.

use std::ffi::OsStr;

/// `CreateProcess` takes 32,767 UTF-16 units. The rest is room for changes
/// between here and the start.
pub(super) const WINDOWS_LIMIT: usize = 32_000;

/// At most how many UTF-16 units the command takes on Windows once quoted.
pub(super) fn units(program: &OsStr, args: &[String]) -> usize {
    // A space, two quotes, and a backslash before every quote and backslash.
    let quoted = |text: &str| {
        let escapes = text.bytes().filter(|b| matches!(b, b'"' | b'\\')).count();
        text.encode_utf16().count() + escapes + 3
    };
    let args: usize = args.iter().map(|arg| quoted(arg)).sum();
    quoted(&program.to_string_lossy()) + args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_utf16_quotes_and_escapes() {
        let args = |list: &[&str]| -> Vec<String> { list.iter().map(|a| a.to_string()).collect() };
        assert_eq!(units(OsStr::new("ab"), &[]), 5);
        assert_eq!(units(OsStr::new("ab"), &args(&["c", ""])), 5 + 4 + 3);
        // `ệ` is one unit of three bytes, the emoji two units.
        assert_eq!(units(OsStr::new("a"), &args(&["\u{1ec7}\u{1f600}"])), 4 + 6);
        assert_eq!(units(OsStr::new("a"), &args(&["{\"\\"])), 4 + 8);
    }
}
