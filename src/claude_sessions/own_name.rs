//! The name Claude Code gives a running session by itself, "app-3f", when it
//! got none at its start. Other sessions write to it by that name.

use std::ffi::OsStr;
use std::path::Path;

use serde_json::Value;

/// A name of Claude is short. More is no name.
const LONGEST: usize = 100;
/// One file is a few hundred bytes.
const LARGEST: u64 = 64 * 1024;

/// What Claude says about the session of process `pid`, else about the newest
/// one with the conversation `claude_id`: it may run below another process.
/// May block.
pub(super) fn own_name(
    config_dir: &Path,
    pid: Option<u32>,
    claude_id: Option<&str>,
) -> Option<String> {
    let running = config_dir.join("sessions");
    let own = pid.and_then(|pid| read(&running.join(format!("{pid}.json"))));
    let is_ours = |row: &Value| claude_id.is_none_or(|id| row["sessionId"] == id);
    let row = own.filter(is_ours).or_else(|| {
        let id = claude_id?;
        let files = running.read_dir().ok()?.flatten().map(|file| file.path());
        let rows = files
            .filter(|path| is_json(path))
            .filter_map(|path| read(&path));
        rows.filter(|row| row["sessionId"] == id)
            .max_by_key(|row| row["startedAt"].as_u64())
    })?;
    let name = super::clean_name(row["name"].as_str()?, LONGEST);
    (!name.is_empty()).then_some(name)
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
}
