//! What native Claude sessions used, and when they ran.
//!
//! They share `agent_sessions` and `agent_commits` with the app's own agent
//! engine. A row has Claude's id of the conversation, so one that goes on
//! with `--resume` stays the same session.

use rusqlite::{OptionalExtension, params};

use super::Database;
use crate::model::{AgentCommit, ClaudeMessageUsage, EndReason, UsageOwner, UsagePlace};

impl Database {
    /// `None` when there is no such session.
    pub fn claude_usage_owner(
        &self,
        chat_session_id: &str,
    ) -> Result<Option<UsageOwner>, rusqlite::Error> {
        // What the app's own engine did in this conversation is in
        // `chat_messages`, stored a moment after the message itself.
        self.conn
            .query_row(
                "SELECT s.workspace_id, w.repository_id,
                        MAX(datetime(s.created_at), COALESCE((
                            SELECT datetime(MAX(m.created_at), '+5 seconds')
                            FROM chat_messages m
                            WHERE m.chat_session_id = s.id AND m.role = 'assistant'
                        ), ''))
                 FROM chat_sessions s JOIN workspaces w ON w.id = s.workspace_id
                 WHERE s.id = ?1",
                [chat_session_id],
                |row| {
                    Ok(UsageOwner {
                        workspace_id: row.get(0)?,
                        repository_id: row.get(1)?,
                        since: row.get(2)?,
                    })
                },
            )
            .optional()
    }

    pub fn claude_usage_place(&self, path: &str) -> Result<UsagePlace, rusqlite::Error> {
        let place = self
            .conn
            .query_row(
                "SELECT offset, guard, turn FROM claude_usage_places WHERE path = ?1",
                [path],
                |row| {
                    Ok(UsagePlace {
                        offset: row.get::<_, i64>(0)?.max(0) as u64,
                        guard: row.get(1)?,
                        turn: row.get(2)?,
                    })
                },
            )
            .optional()?;
        Ok(place.unwrap_or_default())
    }

    /// Store what was read from the transcript `path`, and that it was read
    /// up to `place`. A message that is known stays with its first session.
    pub fn add_claude_usage(
        &self,
        chat_session_id: &str,
        owner: &UsageOwner,
        messages: &[ClaudeMessageUsage],
        (path, place): (&str, &UsagePlace),
    ) -> Result<(), rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        {
            // The usage of a message grows while Claude writes it.
            let mut add = tx.prepare_cached(
                "INSERT INTO claude_message_usage
                     (message_id, chat_session_id, workspace_id, repository_id, turn, model,
                      input_tokens, output_tokens, cache_read_tokens,
                      cache_creation_tokens, cost_usd, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(message_id) DO UPDATE SET
                     model = excluded.model,
                     input_tokens = excluded.input_tokens,
                     output_tokens = excluded.output_tokens,
                     cache_read_tokens = excluded.cache_read_tokens,
                     cache_creation_tokens = excluded.cache_creation_tokens,
                     cost_usd = excluded.cost_usd
                 WHERE excluded.output_tokens >= output_tokens",
            )?;
            for message in messages {
                let tokens = &message.tokens;
                add.execute(params![
                    message.message_id,
                    chat_session_id,
                    owner.workspace_id,
                    owner.repository_id,
                    message.turn,
                    message.model,
                    tokens.input as i64,
                    tokens.output as i64,
                    tokens.cache_read as i64,
                    tokens.cache_write() as i64,
                    message.cost_usd,
                    message.created_at,
                ])?;
            }
            tx.execute(
                "INSERT INTO claude_usage_places (path, offset, guard, turn) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(path) DO UPDATE SET
                     offset = excluded.offset, guard = excluded.guard,
                     turn = excluded.turn",
                params![path, place.offset as i64, place.guard, place.turn],
            )?;
        }
        tx.commit()
    }

    /// The process of a session runs with this conversation from `at` on.
    pub fn begin_claude_run(
        &self,
        claude_session_id: &str,
        chat_session_id: &str,
        owner: &UsageOwner,
        at: &str,
    ) -> Result<(), rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        // Until it has a turn, how it ended before still holds.
        tx.execute(
            "INSERT INTO claude_open_runs (claude_session_id, chat_session_id, outcome)
             VALUES (?1, ?2, (SELECT end_reason FROM agent_sessions WHERE id = ?1))
             ON CONFLICT(claude_session_id) DO UPDATE SET
                 chat_session_id = excluded.chat_session_id",
            params![claude_session_id, chat_session_id],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO agent_sessions (id, workspace_id, repository_id, started_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                claude_session_id,
                owner.workspace_id,
                owner.repository_id,
                at
            ],
        )?;
        self.reopen_agent_session(claude_session_id)?;
        tx.commit()
    }

    /// Claude works from `at` on. `counts`: it is one more turn.
    pub fn claude_turn_began(
        &self,
        claude_session_id: &str,
        chat_session_id: &str,
        counts: bool,
        at: &str,
    ) -> Result<(), rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        self.set_claude_outcome(claude_session_id, chat_session_id, EndReason::Interrupted)?;
        // Another program with this database may have closed it.
        tx.execute(
            "UPDATE agent_sessions
             SET turn_count = turn_count + ?2, last_message_at = ?3,
                 ended_at = NULL, end_reason = NULL
             WHERE id = ?1",
            params![claude_session_id, counts, at],
        )?;
        tx.commit()
    }

    pub fn claude_turn_over(
        &self,
        claude_session_id: &str,
        chat_session_id: &str,
        outcome: EndReason,
        at: &str,
    ) -> Result<(), rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        self.set_claude_outcome(claude_session_id, chat_session_id, outcome)?;
        tx.execute(
            "UPDATE agent_sessions SET last_message_at = ?2 WHERE id = ?1",
            params![claude_session_id, at],
        )?;
        tx.commit()
    }

    fn set_claude_outcome(
        &self,
        claude_session_id: &str,
        chat_session_id: &str,
        outcome: EndReason,
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO claude_open_runs (claude_session_id, chat_session_id, outcome)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(claude_session_id) DO UPDATE SET outcome = excluded.outcome",
            params![claude_session_id, chat_session_id, outcome.as_str()],
        )?;
        Ok(())
    }

    /// The process is gone since `at`, or since Claude last did something if
    /// nobody saw it end. A conversation in which nobody said anything was
    /// no session.
    pub fn end_claude_run(
        &self,
        claude_session_id: &str,
        at: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        let outcome: Option<String> = tx
            .query_row(
                "SELECT outcome FROM claude_open_runs WHERE claude_session_id = ?1",
                [claude_session_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        if outcome.is_none() {
            tx.execute(
                "DELETE FROM agent_sessions
                 WHERE id = ?1 AND turn_count = 0 AND ended_at IS NULL",
                [claude_session_id],
            )?;
        }
        let completed = outcome
            .as_deref()
            .map(|outcome| outcome == EndReason::Completed.as_str());
        tx.execute(
            "UPDATE agent_sessions
             SET ended_at = COALESCE(?2, last_message_at, started_at),
                 completed_ok = COALESCE(?3, completed_ok), end_reason = ?4
             WHERE id = ?1 AND ended_at IS NULL",
            params![claude_session_id, at, completed, outcome],
        )?;
        // Its workspace may have been deleted while it ran.
        tx.execute(
            "UPDATE deleted_agent_sessions
             SET ended_at = COALESCE(?2, last_message_at, started_at),
                 completed_ok = COALESCE(?3, completed_ok)
             WHERE id = ?1 AND ended_at IS NULL",
            params![claude_session_id, at, completed],
        )?;
        tx.execute(
            "DELETE FROM claude_open_runs WHERE claude_session_id = ?1",
            [claude_session_id],
        )?;
        tx.commit()
    }

    /// Every conversation with a process, and its session.
    pub fn open_claude_runs(&self) -> Result<Vec<(String, String)>, rusqlite::Error> {
        let mut query = self
            .conn
            .prepare("SELECT claude_session_id, chat_session_id FROM claude_open_runs")?;
        query
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    /// Commits made while Claude worked. One that the project has already,
    /// from whatever session, isn't counted again.
    pub fn add_claude_commits(
        &self,
        claude_session_id: &str,
        owner: &UsageOwner,
        mut commits: Vec<AgentCommit>,
    ) -> Result<(), rusqlite::Error> {
        let mut known = self.conn.prepare(
            "SELECT EXISTS (SELECT 1 FROM agent_commits
                            WHERE commit_hash = ?1 AND repository_id = ?2)
                 OR EXISTS (SELECT 1 FROM deleted_agent_commits
                            WHERE commit_hash = ?1 AND repository_id = ?2)",
        )?;
        let mut is_new = |commit: &AgentCommit| {
            let is_known = known
                .query_row(params![commit.commit_hash, owner.repository_id], |row| {
                    row.get::<_, bool>(0)
                });
            !is_known.unwrap_or(false)
        };
        commits.retain(&mut is_new);
        if commits.is_empty() {
            return Ok(());
        }
        self.insert_agent_commits_batch(
            &owner.workspace_id,
            &owner.repository_id,
            Some(claude_session_id),
            &commits,
        )
    }
}
