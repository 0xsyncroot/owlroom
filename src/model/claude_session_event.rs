/// Something that people did or decided in a native Claude session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaudeSessionEvent {
    /// Milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// `message`, `answer`, `denied` and so on.
    pub kind: String,
    /// `None` when nobody can tell who it was.
    pub who_name: Option<String>,
    pub who_role: Option<String>,
    /// Done on the machine that runs the session.
    pub from_host: bool,
    /// `Viewer::pairing`. Only for this computer.
    pub pairing: String,
    pub text: String,
    pub detail: Option<String>,
    /// Claude's id for the message it belongs to.
    pub prompt_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeSessionEventRow {
    pub id: String,
    pub chat_session_id: String,
    pub event: ClaudeSessionEvent,
}
