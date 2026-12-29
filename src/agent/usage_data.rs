//! Whether Claude Code tells Anthropic how it is used.
//!
//! The conversation goes where the person signed in, or to their own gateway.
//! Beside it, Claude Code sends usage events and reports about its own errors
//! to Anthropic, also with a gateway. One setting stops both for every
//! `claude` that the app starts.
//!
//! `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` would stop more, but with it
//! Claude Code no longer updates itself, which nobody expects from this
//! setting. The Privacy page says how to set it by hand.

use std::sync::atomic::{AtomicBool, Ordering};

use tokio::process::Command;

/// `false` stops it. On as long as nobody chose, as in Claude Code itself.
pub const SETTING: &str = "claude_usage_data_enabled";

/// Claude Code reads only whether they are there, so to send again they are
/// left out, never set to `0`.
const OPT_OUTS: [&str; 2] = ["DISABLE_TELEMETRY", "DISABLE_ERROR_REPORTING"];

static STOPPED: AtomicBool = AtomicBool::new(false);

/// Take over what is saved under [`SETTING`], at the start of the app and
/// after each change. A `claude` that runs already keeps what it began with.
pub fn choose(saved: Option<&str>) {
    STOPPED.store(stops(saved), Ordering::Relaxed);
}

fn stops(saved: Option<&str>) -> bool {
    saved == Some("false")
}

/// For each command that starts `claude`. Without the setting, what the person
/// has in their own environment stays as it is.
pub(crate) fn apply(cmd: &mut Command) {
    apply_if(STOPPED.load(Ordering::Relaxed), cmd);
}

fn apply_if(stopped: bool, cmd: &mut Command) {
    if stopped {
        cmd.envs(OPT_OUTS.map(|name| (name, "1")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_no_stops_it() {
        assert!(stops(Some("false")));
        for saved in [None, Some("true"), Some("")] {
            assert!(!stops(saved), "{saved:?}");
        }
    }

    #[test]
    fn a_command_gets_both_opt_outs_or_nothing() {
        let set = |stopped| {
            let mut cmd = crate::process::command("claude");
            cmd.env("DISABLE_TELEMETRY", "");
            apply_if(stopped, &mut cmd);
            let envs = cmd.as_std().get_envs();
            let text = |(key, value): (&std::ffi::OsStr, Option<&std::ffi::OsStr>)| {
                format!("{}={}", key.display(), value.unwrap_or_default().display())
            };
            envs.map(text).collect::<Vec<_>>()
        };
        assert_eq!(set(false), ["DISABLE_TELEMETRY="]);
        assert_eq!(
            set(true),
            ["DISABLE_ERROR_REPORTING=1", "DISABLE_TELEMETRY=1"]
        );
    }
}
