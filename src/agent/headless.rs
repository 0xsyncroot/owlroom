//! The one switch for Claude's print mode (`claude -p` / `--print`).
//!
//! Claude runs as the unmodified interactive CLI in a terminal
//! ([`crate::claude_sessions`]), so no feature may start it headless. The
//! print-mode engine stays in the tree, and every place that would spawn it
//! asks here first.

/// Whether Claude may be started in print mode.
pub const CLAUDE_HEADLESS_ENABLED: bool = false;

/// Shown to the user by the features that need print mode.
pub const CLAUDE_HEADLESS_OFF: &str =
    "Claude runs in the native CLI in this build, so this feature is off for Claude.";

/// Call before every print-mode spawn of `claude`. The engine's own unit
/// tests run it against fake binaries and pass.
pub fn ensure_claude_headless() -> Result<(), String> {
    if cfg!(test) || testing::allowed() {
        return Ok(());
    }
    check(CLAUDE_HEADLESS_ENABLED)
}

/// For the integration tests of the engine, which link the library as the app
/// does. Not in release builds.
#[doc(hidden)]
pub mod testing {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ALLOWED: AtomicBool = AtomicBool::new(false);

    /// Let this test process run the print-mode engine.
    #[cfg(debug_assertions)]
    pub fn allow_print_mode() {
        ALLOWED.store(true, Ordering::Relaxed);
    }

    pub(super) fn allowed() -> bool {
        cfg!(debug_assertions) && ALLOWED.load(Ordering::Relaxed)
    }
}

fn check(enabled: bool) -> Result<(), String> {
    if enabled {
        Ok(())
    } else {
        Err(CLAUDE_HEADLESS_OFF.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_mode_is_off_and_says_why() {
        const { assert!(!CLAUDE_HEADLESS_ENABLED) };
        assert_eq!(check(false), Err(CLAUDE_HEADLESS_OFF.to_string()));
        assert_eq!(check(true), Ok(()));
    }

    /// Each engine entry point asks before it builds or spawns anything.
    #[test]
    fn every_print_mode_spawn_asks_first() {
        for (file, src, entry) in [
            (
                "process.rs",
                include_str!("process.rs"),
                "pub async fn run_turn(",
            ),
            (
                "session.rs",
                include_str!("session.rs"),
                "pub async fn start(",
            ),
            (
                "naming.rs",
                include_str!("naming.rs"),
                "async fn run_claude_naming_prompt(",
            ),
        ] {
            let body = &src[src.find(entry).unwrap_or_else(|| panic!("{file}: {entry}"))..];
            let guard = body
                .find("ensure_claude_headless()?")
                .unwrap_or_else(|| panic!("{file} has no guard"));
            let resolve = body.find("resolve_claude_path()").unwrap();
            assert!(guard < resolve, "{file} resolves claude before the guard");
        }
    }
}
