/// Where a chat session belongs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeSessionHome {
    pub workspace_id: String,
    pub repository_id: String,
    /// The lead session that opened it.
    pub parent_session_id: Option<String>,
    pub is_lead: bool,
    /// What other Claude sessions call it, when it was given a name.
    pub claude_name: Option<String>,
}
