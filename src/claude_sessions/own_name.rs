//! The name Claude Code gives a running session by itself, "app-3f", when it
//! got none at its start. Other sessions write to it by that name.

use std::ffi::OsStr;
use std::path::Path;

use serde_json::Value;

use crate::process_tree::start_time_ms;

/// A name of Claude is short. More is no name.
const LONGEST: usize = 100;
/// One file is a few hundred bytes.
const LARGEST: u64 = 64 * 1024;
/// The time at which a process began is not exact everywhere.
const CLOCKS_MS: u64 = 2_000;

/// What Claude says about the session of process `pid`, else about the newest
/// one with the conversation `claude_id`: it may run below another process.
/// May block.
pub(super) fn own_name(
    config_dir: &Path,
    pid: Option<u32>,
    claude_id: Option<&str>,
) -> Option<String> {
    let row = row_of(config_dir, pid, claude_id, |_, _| true)?;
    let name = super::clean_name(row["name"].as_str()?, LONGEST);
    (!name.is_empty()).then_some(name)
}

/// Where the session takes messages of others. `None` as long as it doesn't.
/// May block.
pub(super) fn address(
    config_dir: &Path,
    pid: Option<u32>,
    claude_id: Option<&str>,
) -> Option<String> {
    let row = row_of(config_dir, pid, claude_id, is_running)?;
    let address = row["messagingSocketPath"].as_str()?;
    (!address.is_empty()).then(|| address.to_string())
}

/// Whether somebody controls it from elsewhere, through Claude Code itself.
/// May block.
pub(super) fn has_bridge(config_dir: &Path, pid: Option<u32>, claude_id: Option<&str>) -> bool {
    let row = row_of(config_dir, pid, claude_id, |_, _| true);
    row.is_some_and(|row| {
        row["bridgeSessionId"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    })
}

/// `counts` is asked about each row that is not the one of `pid`.
fn row_of(
    config_dir: &Path,
    pid: Option<u32>,
    claude_id: Option<&str>,
    counts: impl Fn(&Path, &Value) -> bool,
) -> Option<Value> {
    let running = config_dir.join("sessions");
    let own = pid.and_then(|pid| read(&running.join(format!("{pid}.json"))));
    let is_ours = |row: &Value| claude_id.is_none_or(|id| row["sessionId"] == id);
    own.filter(is_ours).or_else(|| {
        let id = claude_id?;
        let files = running.read_dir().ok()?.flatten().map(|file| file.path());
        let rows = files
            .filter(|path| is_json(path))
            .filter_map(|path| read(&path).map(|row| (path, row)));
        rows.filter(|(path, row)| row["sessionId"] == id && counts(path, row))
            .map(|(_, row)| row)
            .max_by_key(|row| row["startedAt"].as_u64())
    })
}

/// Whether the process that wrote `row` is still there. One that was ended
/// leaves its file behind, and its number may be another one's by now.
fn is_running(path: &Path, row: &Value) -> bool {
    let pid = path.file_stem().and_then(OsStr::to_str);
    let began = pid.and_then(|pid| start_time_ms(pid.parse().ok()?));
    let said = row["startedAt"].as_u64();
    began.is_some_and(|began| said.is_none_or(|said| began <= said + CLOCKS_MS))
}

fn is_json(path: &Path) -> bool {
    path.extension() == Some(OsStr::new("json"))
}

fn read(path: &Path) -> Option<Value> {
    let found = path.metadata().ok()?;
    (found.is_file() && found.len() <= LARGEST).then_some(())?;
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_found_by_its_process_or_its_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let running = dir.path().join("sessions");
        std::fs::create_dir(&running).unwrap();
        let add = |pid: u32, id: &str, name: &str, at: u64| {
            let row = serde_json::json!({"sessionId": id, "name": name, "startedAt": at});
            std::fs::write(running.join(format!("{pid}.json")), row.to_string()).unwrap();
        };
        add(10, "a", "app-3f", 5);
        add(11, "b", "app-07", 5);
        // Left by one that crashed.
        add(12, "b", "app-99", 3);
        std::fs::write(running.join("13.json"), "{").unwrap();
        let name = |pid, id| own_name(dir.path(), pid, id);
        assert_eq!(name(Some(10), None).as_deref(), Some("app-3f"));
        assert_eq!(name(Some(10), Some("a")).as_deref(), Some("app-3f"));
        // Its number was somebody else's before.
        assert_eq!(name(Some(10), Some("b")).as_deref(), Some("app-07"));
        assert_eq!(name(Some(99), Some("b")).as_deref(), Some("app-07"));
        assert_eq!(name(Some(13), None), None);
        assert_eq!(name(None, None), None);
        assert_eq!(own_name(&running, Some(10), Some("a")), None);
    }

    #[test]
    fn it_tells_where_messages_go_and_who_else_controls_it() {
        let dir = tempfile::tempdir().unwrap();
        let running = dir.path().join("sessions");
        std::fs::create_dir(&running).unwrap();
        let of = |row: Value| {
            std::fs::write(running.join("10.json"), row.to_string()).unwrap();
            let id = Some("a");
            (
                address(dir.path(), Some(10), id),
                has_bridge(dir.path(), Some(10), id),
            )
        };
        let row = serde_json::json!({"sessionId": "a"});
        assert_eq!(of(row), (None, false));
        let row = serde_json::json!({
            "sessionId": "a", "messagingSocketPath": "/s", "bridgeSessionId": "b"});
        assert_eq!(of(row), (Some("/s".to_string()), true));
    }

    /// A session that rested and goes on: the old process can't take a message.
    #[test]
    fn nobody_writes_to_a_process_that_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let running = dir.path().join("sessions");
        std::fs::create_dir(&running).unwrap();
        let add = |pid: u32, at: u64| {
            let row = serde_json::json!({
                "sessionId": "a", "messagingSocketPath": format!("/{at}"), "startedAt": at});
            std::fs::write(running.join(format!("{pid}.json")), row.to_string()).unwrap();
        };
        // It runs below the one that we started, whose number we know.
        let found = || address(dir.path(), Some(u32::MAX - 1), Some("a"));
        let own = std::process::id();
        add(u32::MAX - 2, u64::MAX / 2);
        assert_eq!(found(), None);
        // Its number is ours now.
        add(own, 5);
        assert_eq!(found(), None);
        let now = start_time_ms(own).unwrap() + 100;
        add(own, now);
        assert_eq!(found(), Some(format!("/{now}")));
    }
}
