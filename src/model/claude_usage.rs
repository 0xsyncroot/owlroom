/// The tokens of one message, each counted in one field only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClaudeTokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
}

impl ClaudeTokens {
    pub fn cache_write(&self) -> u64 {
        self.cache_write_5m + self.cache_write_1h
    }
}

/// What one message of a native Claude session used.
#[derive(Debug, Clone, PartialEq)]
pub struct ClaudeMessageUsage {
    /// The API's id. Claude copies messages into other transcripts with it.
    pub message_id: String,
    /// Claude's id of the prompt that it answers.
    pub turn: Option<String>,
    pub model: String,
    pub tokens: ClaudeTokens,
    /// `None` when no list price is known.
    pub cost_usd: Option<f64>,
    /// UTC, as SQLite's `datetime()` writes it.
    pub created_at: String,
}

/// Whom the usage of a session counts for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageOwner {
    pub workspace_id: String,
    pub repository_id: String,
    /// Messages from before are not of this session, or were counted already.
    pub since: String,
}

/// How far a transcript was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsagePlace {
    pub offset: u64,
    /// The bytes before `offset`.
    pub guard: Vec<u8>,
    /// The last prompt before `offset`.
    pub turn: Option<String>,
}
