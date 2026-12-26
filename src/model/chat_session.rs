use serde::Serialize;

use crate::claude_sessions::clean_name;
use crate::model::workspace::AgentStatus;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum SessionStatus {
    Active,
    Archived,
}

impl SessionStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }
}

/// Returned when a string doesn't correspond to any known [`SessionStatus`].
/// Surfacing the unknown value (instead of silently coercing) lets callers
/// detect corrupted DB rows or values written by a forward-version of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseSessionStatusError(pub String);

impl std::fmt::Display for ParseSessionStatusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown SessionStatus value: {:?}", self.0)
    }
}

impl std::error::Error for ParseSessionStatusError {}

impl std::str::FromStr for SessionStatus {
    type Err = ParseSessionStatusError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "active" => Ok(Self::Active),
            "archived" => Ok(Self::Archived),
            other => Err(ParseSessionStatusError(other.to_string())),
        }
    }
}

/// Kind of input the agent is waiting for. Mirrors `AttentionKind` in
/// `src-tauri/src/state.rs` but as an owned string so the lib crate stays
/// free of Tauri deps.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum AttentionKind {
    Ask,
    Plan,
}

impl AttentionKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Ask => "ask",
            Self::Plan => "plan",
        }
    }
}

/// Maximum length of a session name in characters. Matches the cap the
/// Haiku auto-namer applies so user-entered names and auto-generated names
/// share the same bound.
pub const SESSION_NAME_MAX_CHARS: usize = 60;

/// Normalize a user-supplied session name: one line without hidden
/// characters, as the name of a person ([`clean_name`]). Rejects a name with
/// nothing to see in it, and caps at `SESSION_NAME_MAX_CHARS` characters (not
/// bytes) so we can't split a multi-byte codepoint.
pub fn validate_session_name(name: &str) -> Result<String, &'static str> {
    let clean = clean_name(name, SESSION_NAME_MAX_CHARS);
    if clean.is_empty() {
        return Err("Name cannot be empty");
    }
    Ok(clean)
}

/// A conversation within a workspace. Each session has its own Claude CLI
/// subprocess, its own message history, and its own checkpoint timeline.
/// A workspace always has at least one active session.
#[derive(Debug, Clone, Serialize)]
pub struct ChatSession {
    pub id: String,
    pub workspace_id: String,
    /// Claude CLI `--resume` UUID. `None` until the first turn completes.
    pub session_id: Option<String>,
    pub name: String,
    /// `true` once the user renames the session — Haiku auto-naming never
    /// overwrites a user-edited name.
    pub name_edited: bool,
    pub turn_count: u32,
    pub sort_order: i32,
    pub status: SessionStatus,
    pub created_at: String,
    pub archived_at: Option<String>,
    /// Redacted, shell-quoted `claude` invocation captured the first time
    /// the agent process spawns for this session. `None` for sessions that
    /// pre-date this feature, or whose first spawn raced with a write
    /// failure. UI renders a banner only when `Some`.
    pub cli_invocation: Option<String>,
    /// The lead session that opened this one.
    pub parent_session_id: Option<String>,
    /// It has the tool to open others.
    pub is_lead: bool,
    /// What other Claude sessions call it, when it was given a name.
    pub claude_name: Option<String>,
    /// Turns or helpers of it are stored. Claude Code keeps its own, so that
    /// nobody has to ask for those of its sessions.
    pub has_turns: bool,
    /// Runtime agent status — defaults to `Idle` when loaded from DB; the
    /// command layer overlays the live `AppState.agents` view on top.
    pub agent_status: AgentStatus,
    /// Runtime attention flag — defaults to `false` from DB.
    pub needs_attention: bool,
    /// Runtime attention kind — defaults to `None` from DB.
    pub attention_kind: Option<AttentionKind>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_name_is_one_line_without_hidden_characters() {
        let clean = |name: &str| validate_session_name(name).unwrap();
        assert_eq!(clean("Fix\nlogin\tnow"), "Fix login now");
        assert_eq!(
            clean("a\u{202e}b\u{200b}c\u{7}\u{1b}d\u{feff}\u{2066}"),
            "abcd"
        );
        for hidden in ["", " \n ", "\u{200b}\u{202e}", "\u{3164}"] {
            assert!(validate_session_name(hidden).is_err(), "{hidden:?}");
        }
    }

    #[test]
    fn an_ordinary_name_stays_as_it_is() {
        for name in [
            "Sửa lỗi đăng nhập – bước 2 (gấp) 🚀",
            "Đội 👩🏽\u{200d}💻 và ❤\u{fe0f}",
        ] {
            assert_eq!(validate_session_name(name).unwrap(), name);
        }
        let long = "ệ".repeat(SESSION_NAME_MAX_CHARS + 5);
        let capped = validate_session_name(&format!("  {long}  ")).unwrap();
        assert_eq!(capped, "ệ".repeat(SESSION_NAME_MAX_CHARS));
    }
}
