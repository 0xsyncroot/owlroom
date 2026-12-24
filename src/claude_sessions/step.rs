//! What a working session does right now, in one line.

use serde::Serialize;

/// The tool that began last and still runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaudeStep {
    pub name: String,
    /// The name, and the title of its entry in the chat: `Edit: hub.rs`.
    pub title: String,
    /// What Claude says it is for, else the task on its list.
    pub about: Option<String>,
    pub at_ms: i64,
    /// So many others run next to it.
    pub more: u32,
}
