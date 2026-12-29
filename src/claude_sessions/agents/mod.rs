//! One session that goes from Claude to Codex or Antigravity and back.
//!
//! One agent at a time holds a session and runs in its terminal as it is.
//! There is one conversation file, always in Claude Code's format, whoever
//! holds the session: the chat reads it, and Claude goes on from it with
//! `--resume`.
//!
//! - [`record`]: that file. A copy of Claude's own, made when another agent
//!   first takes over, so that the original stays as it was.
//! - [`chain`]: the conversation in it, from its end.
//! - [`talk`]: turns what another agent said into lines of that file.
//! - [`codex`], [`antigravity`]: read what these two write themselves, and
//!   how they are started.
//! - [`native`]: reads those files from where we were.
//! - [`seat`]: which conversation goes on, and where.
//! - [`scribe`]: follows the agent that runs, and writes the lines.
//! - [`handover`]: what an agent is told that takes over.
//! - [`switch`]: hands a session over.
//! - [`ask`], [`skills`]: what Codex knows, and what a person can call by
//!   name in it.

// The hook process needs it, too, and that has no terminal.
#[cfg_attr(not(feature = "native-pty"), allow(dead_code))]
pub(super) mod antigravity;
#[cfg(feature = "native-pty")]
pub(super) mod ask;
#[cfg(feature = "native-pty")]
mod chain;
#[cfg(feature = "native-pty")]
pub(super) mod codex;
#[cfg(feature = "native-pty")]
pub(super) mod handover;
#[cfg(feature = "native-pty")]
pub mod launch;
#[cfg(feature = "native-pty")]
mod native;
#[cfg(feature = "native-pty")]
pub(super) mod record;
#[cfg(feature = "native-pty")]
pub(super) mod screen;
#[cfg(feature = "native-pty")]
pub(super) mod scribe;
#[cfg(feature = "native-pty")]
mod seat;
#[cfg(feature = "native-pty")]
pub mod skills;
#[cfg(feature = "native-pty")]
pub mod switch;
#[cfg_attr(not(feature = "native-pty"), allow(dead_code))]
pub(super) mod talk;

#[cfg(feature = "native-pty")]
pub use seat::{Seat, back_to_claude};

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::db::Database;

/// Who runs in the terminal of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionAgent {
    #[default]
    Claude,
    Codex,
    Antigravity,
}

impl SessionAgent {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Antigravity];

    /// As the database, the UI and the conversation file call it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|agent| agent.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    /// As [`crate::missing_cli`] calls its program.
    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "agy",
        }
    }

    pub fn is_claude(&self) -> bool {
        *self == Self::Claude
    }

    /// Who holds the session `id`. One that nobody handed over is Claude's.
    pub fn of(db: &Database, id: &str) -> Result<Self, String> {
        let held = db.session_agent(id).map_err(|e| e.to_string())?;
        Ok(held.as_deref().and_then(Self::from_id).unwrap_or_default())
    }
}

/// What a run of another agent than Claude needs, besides its command.
// Only the terminal reads all of it.
#[cfg_attr(not(feature = "native-pty"), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct OtherRun {
    pub agent: SessionAgent,
    /// The conversation file, and its id.
    pub record: PathBuf,
    pub record_id: String,
    /// Claude's config folder, which has the file.
    pub config_dir: PathBuf,
    /// The agent's own conversation that it goes on with, and the file of it.
    pub(super) own: Option<(String, PathBuf)>,
    /// What happened in the session that the agent has not seen.
    pub(super) handover: Option<String>,
    /// Its own name for the folder it runs in.
    pub(super) folder: String,
}
