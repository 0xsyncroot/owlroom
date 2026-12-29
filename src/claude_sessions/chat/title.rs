//! The title Claude gives a conversation, for sessions and workspaces that
//! nobody named.

use std::sync::Weak;
use std::time::Duration;

use serde_json::Value;

use super::super::ClaudeHost;
use super::super::history::{name_from, short_name};
use super::super::manager::ClaudeSessions;
use super::earlier::first_message;
use super::lines::{Backward, Line, complete_end};
use super::place::Transcript;
use crate::ops::workspace_title::rename_after_title;

/// How far back it may be: Claude repeats it from time to time.
const MAX_BACK: u64 = 512 * 1024;
/// Claude thinks of it next to the first turn, so it may come later.
const LOOKS: [Duration; 3] = [
    Duration::from_millis(300),
    Duration::from_secs(3),
    Duration::from_secs(10),
];

/// A turn is over: use the title, if there is one now.
pub(in super::super) async fn take_over(
    sessions: Weak<ClaudeSessions>,
    id: String,
    transcript: Transcript,
) {
    for wait in LOOKS {
        tokio::time::sleep(wait).await;
        let Some(sessions) = sessions.upgrade() else {
            return;
        };
        let Some(host) = sessions.host() else { return };
        let (id, transcript) = (id.clone(), transcript.clone());
        let naming = host.clone();
        let look = move || rename(&sessions, &*naming, &id, &transcript);
        if let Ok(Some((workspace, title))) = tokio::task::spawn_blocking(look).await {
            return rename_workspace(&*host, &workspace, &title).await;
        }
    }
}

async fn rename_workspace(host: &dyn ClaudeHost, id: &str, title: &str) {
    let Ok(db) = host.open_db() else { return };
    match rename_after_title(db, id, title).await {
        Ok(Some(renamed)) => {
            if let Ok(payload) = serde_json::to_value(&renamed) {
                host.emit("workspace-renamed", payload);
            }
        }
        Ok(None) => {}
        Err(e) => {
            tracing::warn!(target: "owlroom::pty", workspace_id = id, "the workspace keeps its name: {e}");
        }
    }
}

/// The session goes on with a conversation from before, and is called like that
/// one then, unless a person named it. May block.
pub(in super::super) fn of_resumed(host: &dyn ClaudeHost, id: &str, transcript: &Transcript) {
    let Some(first) = first_message(transcript) else {
        return;
    };
    let Ok(db) = host.open_db() else { return };
    let title = db
        .claude_names()
        .ok()
        .and_then(|names| read(transcript, &names));
    let Some(title) = title.or_else(|| name_from(&first)) else {
        return;
    };
    if let Ok(true) = db.set_session_name_from_haiku(id, &title) {
        host.renamed(id, &title);
    }
}

/// The session has the title then. Returns its workspace and the title.
fn rename(
    sessions: &ClaudeSessions,
    host: &dyn ClaudeHost,
    id: &str,
    transcript: &Transcript,
) -> Option<(String, String)> {
    let db = host.open_db().ok()?;
    let title = read(transcript, &db.claude_names().ok()?)?;
    let session = db.get_chat_session(id).ok()??;
    if sessions.is_old_title(host, &db, &session, &title).ok()? {
        return None;
    }
    if session.name != title && db.set_session_name_from_haiku(id, &title).ok()? {
        host.renamed(id, &title);
    }
    Some((session.workspace_id, title))
}

/// The newest title. One that a person gave with `/rename` wins, but not one
/// of the `addresses` of sessions: Claude writes what we start it with there.
pub(in super::super) fn read(transcript: &Transcript, addresses: &[String]) -> Option<String> {
    let file = transcript.open().ok()??;
    let end = complete_end(&file).ok()?;
    let mut lines = Backward::new(&file, end);
    let mut own = None;
    while let Ok(Some(line)) = lines.next() {
        if end - line.offset() > MAX_BACK {
            break;
        }
        let Line::Text(_, text) = line else { continue };
        let start = String::from_utf8_lossy(&text[..text.len().min(200)]);
        if !start.contains("-title\"") {
            continue;
        }
        let Ok(row) = serde_json::from_slice::<Value>(&text) else {
            continue;
        };
        let title = |key: &str| row[key].as_str().and_then(short_name);
        let is_address = |name: &str| addresses.iter().any(|one| one == name);
        match row["type"].as_str() {
            Some("custom-title") if row["customTitle"].as_str().is_some_and(is_address) => {}
            Some("custom-title") => return title("customTitle").or(own),
            Some("ai-title") => own = own.or_else(|| title("aiTitle")),
            _ => {}
        }
    }
    own
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_title_counts_and_a_persons_wins() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let read_after = |text: &str| {
            std::fs::write(file.path(), text).unwrap();
            read(&Transcript::at(file.path()), &["app-3f".to_string()])
        };
        let ai = |title: &str| format!("{{\"type\":\"ai-title\",\"aiTitle\":\"{title}\"}}\r\n");
        let own = "{\"type\":\"custom-title\",\"customTitle\":\"Mine\"}\n";
        let said = "{\"type\":\"user\",\"message\":\"an ai-title\"}\n";
        assert_eq!(read_after(said), None);
        let two = ai("Phép cộng") + said + &ai("Phép cộng 2+2") + said;
        assert_eq!(read_after(&two).as_deref(), Some("Phép cộng 2+2"));
        let named = own.to_string() + &two;
        assert_eq!(read_after(&named).as_deref(), Some("Mine"));
        // What other sessions call it is no title.
        let started = |two: &str| two.to_string() + &own.replace("Mine", "app-3f");
        assert_eq!(read_after(&started(&two)).as_deref(), Some("Phép cộng 2+2"));
        assert_eq!(read_after(&started(&named)).as_deref(), Some("Mine"));
        assert_eq!(read_after(&ai("")), None);
        // Half a line is not read yet.
        assert_eq!(read_after(ai("Later").trim_end()), None);
    }
}
