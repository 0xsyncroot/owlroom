//! How much Claude asks before it acts. Its terminal goes round the modes
//! with Shift+Tab and names the one that is on below the input box.

use std::time::Duration;

use tokio::time::Instant;

use super::manager::ClaudeSessions;
use super::prompt::{POLL, SOMEONE_IS_TYPING, WAITING_FOR_ANSWER};
use super::question::HOST_DECIDES;
use super::{ActivityState, NOT_FOUND, Viewer};

/// This Claude does not offer the mode.
pub const MODE_NOT_AVAILABLE: &str = "MODE_NOT_AVAILABLE";
/// The terminal does not say which mode is on.
pub const MODE_UNKNOWN: &str = "MODE_UNKNOWN";
pub(super) const STILL_WORKING: &str = "Claude is still working. Try again when it is done.";

/// Claude's names, and how its terminal shows them.
const MODES: [(&str, &str); 5] = [
    ("bypassPermissions", "bypass permissions on"),
    ("auto", "auto mode on"),
    ("default", "manual mode on"),
    ("acceptEdits", "accept edits on"),
    ("plan", "plan mode on"),
];
const SHIFT_TAB: &[u8] = b"\x1b[Z";
const SHOWN_WITHIN: Duration = Duration::from_secs(1);

/// Claude's own name for a mode, when it is one we know.
pub(super) fn known(name: &str) -> Option<&'static str> {
    let mut names = MODES.iter().map(|(name, _)| *name);
    names.find(|known| *known == name)
}

/// The mode named in the rows below the input box.
pub(super) fn shown_in(footer: &[String]) -> Option<&'static str> {
    footer.iter().find_map(|row| {
        // Behind a symbol, and before a hint about the keys.
        let text = row.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
        let is_shown = |(_, shown): &&(&str, &str)| text.starts_with(shown);
        MODES.iter().find(is_shown).map(|(name, _)| *name)
    })
}

impl ClaudeSessions {
    /// Press Shift+Tab like a person until Claude shows the mode `wanted`.
    /// After a whole round it is back where it was.
    pub async fn set_mode(&self, id: &str, by: &Viewer, wanted: &str) -> Result<(), String> {
        let wanted = known(wanted).ok_or(MODE_NOT_AVAILABLE)?;
        if !self.may_send(id, by) {
            return Err(NOT_FOUND.to_string());
        }
        let running = self.running(id).ok_or(NOT_FOUND)?;
        self.leave_side_question(id, &running).await?;
        let _input = running.input.lock().await;
        if !self.may_decide(id, by.is_local()) {
            return Err(HOST_DECIDES.to_string());
        }
        let first = self.hub.mode(id);
        let mut now = first;
        for _ in 0..=MODES.len() {
            if !self.may_send(id, by) {
                return Err(NOT_FOUND.to_string());
            }
            self.nothing_open(id)?;
            let input_box = self.hub.input_box(id).ok_or(WAITING_FOR_ANSWER)?;
            let before = now.ok_or(MODE_UNKNOWN)?;
            if before == wanted {
                if first != Some(wanted) {
                    self.hub.decisions(id, |known| known.mode_set(wanted));
                    self.did(id, "mode", wanted, Some(by));
                }
                self.touched(id);
                return Ok(());
            }
            if !input_box.is_empty() {
                // The key may mean something else in what they type.
                return Err(SOMEONE_IS_TYPING.to_string());
            }
            if self
                .get(id)
                .is_some_and(|s| s.state == ActivityState::Running)
            {
                return Err(STILL_WORKING.to_string());
            }
            running.pty.write(SHIFT_TAB).await?;
            let deadline = Instant::now() + SHOWN_WITHIN;
            loop {
                tokio::time::sleep(POLL).await;
                now = self.hub.mode(id);
                if now.is_some_and(|now| now != before) {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err(MODE_UNKNOWN.to_string());
                }
            }
            if now == first {
                break;
            }
        }
        Err(MODE_NOT_AVAILABLE.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mode_is_read_below_the_box() {
        let shown = |row: &str| shown_in(&["──────".to_string(), row.to_string()]);
        let bypass = "  ⏵⏵ bypass permissions on (shift+tab to cycle) · ← for agents";
        assert_eq!(shown(bypass), Some("bypassPermissions"));
        assert_eq!(shown("  ⏸ plan mode on (shift+tab to cycle)"), Some("plan"));
        assert_eq!(shown("  manual mode on"), Some("default"));
        assert_eq!(shown("  ? for shortcuts"), None);
        assert_eq!(shown("  he said plan mode on"), None);
        assert_eq!(known("acceptEdits"), Some("acceptEdits"));
        assert_eq!(known("accept edits"), None);
    }
}
