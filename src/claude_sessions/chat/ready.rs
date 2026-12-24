//! Whether Claude shows its input box, read from the terminal.
//!
//! Before the first one Claude asks whatever it needs to know: whether to
//! trust the folder, about bypassed permissions, about a browser extension.
//! None of that comes with a hook, so a person has to see the terminal.

/// How far back to look, in bytes of output.
pub(super) const SCREEN_BYTES: usize = 32 * 1024;

/// `dense` is the output without whitespace; what comes last in it is on the
/// screen. The box is a `❯` right below a line, with hints under it. A
/// question has its title below the line, and says at its end what the keys
/// do.
pub(super) fn shows_input_box(dense: &str) -> bool {
    let last = |marks: &[&str]| marks.iter().filter_map(|mark| dense.rfind(mark)).max();
    let input = last(&["─❯", "?forshortcuts", "(shift+tab", "⏵⏵"]);
    let question = last(&[
        "toconfirm",
        "tocancel",
        "toselect",
        "Toconfirm",
        "Tocancel",
        "Toselect",
    ]);
    input.is_some() && input > question
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ends of what 2.1.354 and 2.1.310 draw.
    #[test]
    fn questions_at_the_start_are_not_the_input_box() {
        let trust = "────Trustthisfolder?/w❯No,exitYes,Itrustthisfolderentertoconfirm·esctocancel";
        let bypass = "────WARNING:ClaudeCoderunninginBypassPermissionsmode❯No,exitYes,Iaccept\
                      Entertoconfirm·Esctocancel";
        let browser = "────ClaudeinChromeextensiondetected❯No,keepbrowsertoolsoffYes,usemybrowser\
                       entertoconfirm·esctocancel";
        let moved = "No,exit❯Yes,Iaccept";
        let input = "ClaudeCodev2.1.354◐medium·/effort────❯────⏵⏵bypasspermissionson";
        let hint = "────❯Try\"fixtypecheckerrors\"────?forshortcuts";
        for asks in [trust, bypass, browser, moved, ""] {
            assert!(!shows_input_box(asks), "{asks}");
            assert!(shows_input_box(&format!("{asks}{input}")), "{asks}");
            let asks_now = format!("{input}{asks}");
            assert_eq!(shows_input_box(&asks_now), asks.is_empty() || asks == moved);
        }
        assert!(shows_input_box(hint));
    }
}
