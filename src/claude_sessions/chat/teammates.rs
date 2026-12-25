//! Helpers with a name (`@s1-tables`), as Claude Code writes about them. They
//! wait for the next message after each turn, and no task note tells that.

use serde_json::Value;

use super::super::history::teammate_messages;
use super::super::overview::TaskStatus;
use super::row::millis;

pub(super) struct Teammate {
    pub id: String,
    pub name: String,
}

/// The helper that a call has started.
pub(super) fn started(said: &Value) -> Option<Teammate> {
    if said["status"] != "teammate_spawned" {
        return None;
    }
    let of = |key: &str| said[key].as_str().filter(|text| !text.is_empty());
    let name = of("name")?.to_string();
    let id = of("agentId").or_else(|| of("agent_id"));
    Some(Teammate {
        id: id.unwrap_or(&name).to_string(),
        name,
    })
}

/// Whom Claude wrote to. They begin at once, or after their turn.
pub(super) fn messaged(said: &Value) -> Option<String> {
    let to = said["routing"]["target"].as_str()?.strip_prefix('@')?;
    (said["success"] == true && !to.is_empty()).then(|| to.to_string())
}

/// Whom Claude stopped. The result has a number of its own for them.
pub(super) fn stopped(said: &Value, asked: Option<&str>) -> Option<String> {
    let is_one = said["task_type"] == "in_process_teammate";
    let name = asked?.split('@').find(|part| !part.is_empty())?;
    is_one.then(|| name.to_string())
}

/// Something that a helper wrote, or that Claude Code tells about it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Report {
    pub from: String,
    pub text: Option<String>,
    /// How its turn ended, and when.
    pub end: Option<(TaskStatus, i64)>,
}

pub(super) fn first_text(content: &Value) -> &str {
    let first = || content.as_array()?.first()?["text"].as_str();
    content.as_str().or_else(first).unwrap_or_default()
}

/// `None` when `prompt` is something else.
pub(super) fn reports(prompt: &str) -> Option<Vec<Report>> {
    let messages = teammate_messages(prompt)?.into_iter();
    Some(messages.map(|(from, text)| report(from, text)).collect())
}

/// Those that reach Claude while it works.
pub(super) fn mailbox(attachment: &Value) -> Vec<Report> {
    if attachment["type"] != "teammate_mailbox" {
        return Vec::new();
    }
    let messages = attachment["messages"].as_array().into_iter().flatten();
    let of = |message: &Value| {
        let from = message["from"].as_str().unwrap_or_default();
        Some(report(from, message["text"].as_str()?))
    };
    messages.filter_map(of).collect()
}

fn report(from: &str, text: &str) -> Report {
    let text = text.trim();
    let note = text.strip_prefix('{').and_then(|_| {
        let note: Value = serde_json::from_str(text).ok()?;
        note["type"].is_string().then_some(note)
    });
    let Some(note) = note else {
        return Report {
            from: from.to_string(),
            text: (!text.is_empty()).then(|| text.to_string()),
            end: None,
        };
    };
    let status = match (note["type"].as_str(), note["idleReason"].as_str()) {
        (Some("idle_notification"), Some("failed")) => Some(TaskStatus::Failed),
        (Some("idle_notification"), Some("interrupted")) => Some(TaskStatus::Stopped),
        (Some("idle_notification"), _) => Some(TaskStatus::Completed),
        (Some("shutdown_approved"), _) => Some(TaskStatus::Stopped),
        _ => None,
    };
    let at_ms = note["timestamp"].as_str().map_or(0, millis);
    let of = |key: &str| {
        note[key]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let said = ["result", "message", "failureReason", "reason", "subject"];
    Report {
        from: of("from").unwrap_or(from).to_string(),
        text: said.into_iter().find_map(of).map(str::to_string),
        end: status.map(|status| (status, at_ms)),
    }
}

/// The turns of helpers that are over: who, how, and when.
pub(super) fn ended(value: &Value) -> Vec<(String, TaskStatus, i64)> {
    let all = match value["type"].as_str() {
        Some("attachment") => mailbox(&value["attachment"]),
        Some("user") if value["origin"]["kind"] != "human" => {
            reports(first_text(&value["message"]["content"])).unwrap_or_default()
        }
        _ => Vec::new(),
    };
    let ends = all.into_iter().filter_map(|one| {
        let (status, at_ms) = one.end?;
        Some((one.from, status, at_ms))
    });
    ends.collect()
}
