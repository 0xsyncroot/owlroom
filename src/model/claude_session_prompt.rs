use serde::Serialize;

/// A prompt that reached a native Claude session, and who sent it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaudeSessionPrompt {
    pub id: i64,
    /// Milliseconds since the Unix epoch.
    pub sent_at_ms: i64,
    /// Empty when nobody can tell who sent it.
    pub name: String,
    pub role: String,
    /// Sent on the machine that runs the session.
    #[serde(skip)]
    pub from_host: bool,
    /// Of the person, as far as this run of the app knows them.
    pub color: Option<u32>,
    pub text: String,
}

/// What was last sent to one of a workspace's sessions, for its card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaudeLastPrompt {
    pub workspace_id: String,
    pub sent_at_ms: i64,
    /// Empty when nobody can tell who sent it.
    pub name: String,
    pub role: String,
    /// Its beginning.
    pub text: String,
}

/// Who sent a prompt of Claude's transcript.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaudePromptSender {
    /// Claude's id for it. `None` when it was stored by an older version.
    pub prompt_id: Option<String>,
    pub sent_at_ms: i64,
    /// Empty when nobody can tell.
    pub name: String,
    pub role: String,
    /// Sent on the machine that runs the session.
    pub from_host: bool,
    /// `Viewer::pairing`. Only for this computer.
    pub pairing: String,
    pub text: String,
}
