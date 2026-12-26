//! A new session that goes on from the conversation of another one, next to
//! it.
//!
//! Claude writes nothing for a fork before its first message. Until then the
//! fork has the conversation of its original saved, and every start of it is
//! a fork again.

use std::path::Path;

use super::launch::{self, SessionStart};
use crate::agent_backend::AgentBackendRuntime;
use crate::db::Database;
use crate::env_provider::ResolvedEnv;

/// Why a session can't be forked: Claude has no conversation of it yet.
pub const NOTHING_TO_FORK: &str = "NOTHING_TO_FORK";

/// The conversation for the next start of `id`, see [`launch::session_start`].
/// `saved` is the one on its row. Changes nothing: a start can still fail, see
/// [`save`].
pub fn start_for(
    db: &Database,
    id: &str,
    working_dir: &Path,
    saved: Option<&str>,
    runtime: &AgentBackendRuntime,
    resolved_env: Option<&ResolvedEnv>,
) -> Result<SessionStart, String> {
    let start = |saved| launch::session_start(working_dir, saved, runtime, resolved_env);
    let Some(own) = db.claude_fork_id(id).map_err(|e| e.to_string())? else {
        return Ok(start(saved));
    };
    // The app may have ended before it could note that this one began.
    let mine = start(Some(&own));
    let mut original = start(saved);
    if !mine.resume && original.resume {
        original.fork_of = Some(std::mem::replace(&mut original.session_id, own));
        return Ok(original);
    }
    Ok(if mine.resume { mine } else { original })
}

/// Save what `start` opens, and that the session is Claude's once and for all.
/// Before the process starts: a crash must not lose the conversation.
pub fn save(db: &Database, id: &str, start: &SessionStart, turns: u32) -> Result<(), String> {
    let saved = || {
        db.save_chat_session_state(id, start.saved_id(), turns)?;
        if start.fork_of.is_none() {
            db.claude_fork_began(id)?;
        }
        db.set_chat_session_cli_invocation(id, "claude")
    };
    saved()
        .map(drop)
        .map_err(|e: rusqlite::Error| e.to_string())
}

#[cfg(feature = "native-pty")]
mod sessions {
    use std::sync::Arc;

    use super::super::chat::{Transcript, title_of};
    use super::super::lead::CREATED_EVENT;
    use super::super::manager::ClaudeSessions;
    use super::super::team_names::unique_name;
    use super::super::{ClaudeHost, NOT_FOUND};
    use super::NOTHING_TO_FORK;
    use crate::db::Database;
    use crate::factory::orchestration::session_info;
    use crate::model::ChatSession;

    /// What the name of a fork ends with, unless somebody names it.
    const FORK: &str = " (fork)";

    impl ClaudeSessions {
        /// A new session with the conversation of `id` so far. `id` goes on as
        /// before. The new one starts when somebody opens it.
        pub async fn fork(self: &Arc<Self>, id: &str) -> Result<ChatSession, String> {
            let host = self.host().ok_or("Claude sessions are not ready yet")?;
            let (sessions, id) = (self.clone(), id.to_string());
            let forked = move || sessions.create_fork(&*host, &id);
            let forked = tokio::task::spawn_blocking(forked).await;
            forked.map_err(|_| "The session could not be forked".to_string())?
        }

        fn create_fork(&self, host: &dyn ClaudeHost, id: &str) -> Result<ChatSession, String> {
            let text = |e: rusqlite::Error| e.to_string();
            self.fork_begun(id);
            let _one_at_a_time = self.naming();
            let db = host.open_db()?;
            let original = db.get_chat_session(id).map_err(text)?.ok_or(NOT_FOUND)?;
            let transcript = Transcript::saved(host, id)?;
            let transcript = transcript.filter(|transcript| transcript.path().is_file());
            let transcript = transcript.ok_or(NOTHING_TO_FORK)?;
            // What a review may do is tied to its session.
            if session_info(&db, id).map_err(|e| e.to_string())?.reviewer {
                return Err("A review can't be forked".to_string());
            }
            // The row may not have it yet.
            let title = title_of(&transcript, &db.claude_names().map_err(text)?);
            let title = title.as_deref();
            let name = title.filter(|_| !original.name_edited);
            let name = fork_name(&db, &original, name.unwrap_or(&original.name)).map_err(text)?;
            self.know_home(id);
            // What was said in private stays private.
            let like_original = |new: &str| self.hub.sharing(|all| all.stay_private(new, id));
            let new = db.create_claude_fork(&original, &name, like_original);
            let new = new.map_err(text)?;
            self.keep_choices();
            if let Some(title) = title {
                db.save_claude_fork_title(&new.id, title).map_err(text)?;
            }
            self.learn_home(host, &new.id);
            host.opened_by(&new.id, id);
            let row = serde_json::to_value(&new).map_err(|e| e.to_string())?;
            host.emit(CREATED_EVENT, row);
            Ok(new)
        }

        /// Whether `title`, which Claude gives the conversation of `session`,
        /// is only what the original of this fork was called when it was
        /// forked. Then the fork is named after that. May block.
        pub(in super::super) fn is_old_title(
            &self,
            host: &dyn ClaudeHost,
            db: &Database,
            session: &ChatSession,
            title: &str,
        ) -> rusqlite::Result<bool> {
            let id = &session.id;
            let Some(original) = db.claude_fork_original(id)? else {
                return Ok(false);
            };
            if db.claude_fork_title(id)?.as_deref() == Some(title) {
                return Ok(true);
            }
            if session.name == title {
                return Ok(false);
            }
            // Claude found it after the session was forked.
            let of_original = Transcript::saved(host, &original).ok().flatten();
            let addresses = db.claude_names()?;
            let of_original = of_original.and_then(|of| title_of(&of, &addresses));
            if of_original.as_deref() != Some(title) {
                return Ok(false);
            }
            let _one_at_a_time = self.naming();
            db.save_claude_fork_title(id, title)?;
            let person_named = db
                .get_chat_session(&original)?
                .is_some_and(|of| of.name_edited);
            if person_named || without_fork(&session.name) == title {
                return Ok(true);
            }
            let name = fork_name(db, session, title)?;
            if db.set_session_name_from_haiku(id, &name)? {
                host.renamed(id, &name);
            }
            Ok(true)
        }

        /// Claude may have written the first message of a fork: from now on
        /// it has a conversation of its own. May block.
        pub(in super::super) fn fork_begun(&self, id: &str) {
            let Some((claude_id, path)) = self.chats.fork_begun(id) else {
                return;
            };
            let Some(host) = self.host() else { return };
            host.claude_session_id(id, &claude_id);
            let noted = host.open_db().and_then(|db| {
                let path = path.path().to_string_lossy();
                let saved = db.save_claude_transcript(id, &claude_id, &path);
                saved
                    .and_then(|()| db.claude_fork_began(id))
                    .map_err(|e| e.to_string())
            });
            if let Err(e) = noted {
                // The next start finds the transcript.
                tracing::warn!(target: "owlroom::pty", chat_session_id = id, "a fork stays unsaved: {e}");
            }
        }
    }

    /// A name for a fork next to `session`, of something called `name`.
    fn fork_name(db: &Database, session: &ChatSession, name: &str) -> rusqlite::Result<String> {
        let known = db.list_chat_sessions_for_workspace(&session.workspace_id, true)?;
        let taken = known.iter().map(|other| other.name.as_str());
        Ok(unique_name(&format!("{}{FORK}", without_fork(name)), taken))
    }

    /// `Tax` for `Tax (fork)` and `Tax (fork) 2`.
    pub(super) fn without_fork(name: &str) -> &str {
        match name.rsplit_once(FORK) {
            Some((name, number)) if number.chars().all(|c| c == ' ' || c.is_ascii_digit()) => name,
            _ => name,
        }
    }
}

#[cfg(test)]
#[path = "fork_tests.rs"]
mod tests;
