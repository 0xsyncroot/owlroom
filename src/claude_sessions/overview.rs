//! What a session has going on besides the conversation: its background
//! tasks, and the files it changed.

use serde::Serialize;

pub const OVERVIEW_EVENT: &str = "claude-session-overview";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    Agent,
    Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Running,
    Completed,
    Failed,
    /// A person or Claude ended it, or it went with its session.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    pub id: String,
    pub kind: TaskKind,
    pub title: String,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    pub status: TaskStatus,
    /// The tool that started it, in the chat.
    pub entry_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangedFile {
    pub path: String,
    pub at_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Overview {
    /// The last ones that are over, and all that run, in this order.
    pub tasks: Vec<Task>,
    /// All that are over, however they ended.
    pub finished: u32,
    pub failed: u32,
    /// The newest first.
    pub files: Vec<ChangedFile>,
}
