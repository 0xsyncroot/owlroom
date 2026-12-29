//! Which agent holds a native session, see `claude_sessions::agents`.

use rusqlite::{OptionalExtension, params};

use super::Database;

/// What is known of one agent in a session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionAgentRow {
    pub agent: String,
    pub is_current: bool,
    pub conversation_id: Option<String>,
    /// The agent's own file of it.
    pub transcript_path: Option<String>,
    /// How much of that is in the session's conversation file, in bytes.
    pub read_to: u64,
    pub limited_at_ms: Option<i64>,
    pub limited_until_ms: Option<i64>,
    /// What a person chose for this session. `None`: as the agent's own
    /// settings say.
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl Database {
    /// The agent that holds the session. `None` for one that only Claude had.
    pub fn session_agent(&self, id: &str) -> Result<Option<String>, rusqlite::Error> {
        let sql = "SELECT agent FROM session_agents WHERE chat_session_id = ?1 AND is_current = 1";
        let row = self.conn.query_row(sql, [id], |row| row.get(0));
        row.optional()
    }

    pub fn set_session_agent(&self, id: &str, agent: &str) -> Result<(), rusqlite::Error> {
        let all = self.conn.unchecked_transaction()?;
        all.execute(
            "UPDATE session_agents SET is_current = 0 WHERE chat_session_id = ?1",
            [id],
        )?;
        all.execute(
            "INSERT INTO session_agents (chat_session_id, agent, is_current) VALUES (?1, ?2, 1)
             ON CONFLICT(chat_session_id, agent) DO UPDATE SET is_current = 1",
            [id, agent],
        )?;
        all.commit()
    }

    /// `path` and `read_to`: see [`SessionAgentRow`].
    pub fn save_agent_conversation(
        &self,
        id: &str,
        agent: &str,
        conversation: &str,
        (path, read_to): (Option<&str>, u64),
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO session_agents
                 (chat_session_id, agent, conversation_id, transcript_path, read_to)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(chat_session_id, agent) DO UPDATE SET
                 conversation_id = excluded.conversation_id,
                 transcript_path = excluded.transcript_path,
                 read_to = excluded.read_to",
            params![id, agent, conversation, path, read_to as i64],
        )?;
        Ok(())
    }

    /// Its usage limit is reached since `at_ms`. `None`: it answers again.
    pub fn save_agent_limit(
        &self,
        id: &str,
        agent: &str,
        at_ms: Option<i64>,
        until_ms: Option<i64>,
    ) -> Result<(), rusqlite::Error> {
        if at_ms.is_none() {
            // Most sessions have no row, and need none.
            self.conn.execute(
                "UPDATE session_agents SET limited_at_ms = NULL, limited_until_ms = NULL
                 WHERE chat_session_id = ?1 AND agent = ?2",
                [id, agent],
            )?;
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO session_agents (chat_session_id, agent, limited_at_ms, limited_until_ms)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(chat_session_id, agent) DO UPDATE SET
                 limited_at_ms = excluded.limited_at_ms,
                 limited_until_ms = excluded.limited_until_ms",
            params![id, agent, at_ms, until_ms],
        )?;
        Ok(())
    }

    /// A person chose `model` for this session.
    pub fn choose_agent_model(
        &self,
        id: &str,
        agent: &str,
        model: &str,
        effort: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO session_agents (chat_session_id, agent, model, effort)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(chat_session_id, agent) DO UPDATE SET
                 model = excluded.model, effort = excluded.effort",
            params![id, agent, model, effort],
        )?;
        Ok(())
    }

    /// `agent` uses `model` now. That counts where a person chose one before:
    /// they changed it in its own terminal since.
    pub fn agent_uses_model(
        &self,
        id: &str,
        agent: &str,
        model: &str,
        effort: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "UPDATE session_agents SET model = ?3, effort = COALESCE(?4, effort)
             WHERE chat_session_id = ?1 AND agent = ?2 AND model IS NOT NULL",
            params![id, agent, model, effort],
        )?;
        Ok(())
    }

    pub fn session_agents(&self, id: &str) -> Result<Vec<SessionAgentRow>, rusqlite::Error> {
        let mut query = self.conn.prepare(
            "SELECT agent, is_current, conversation_id, transcript_path, read_to,
                    limited_at_ms, limited_until_ms, model, effort
             FROM session_agents WHERE chat_session_id = ?1",
        )?;
        let rows = query.query_map([id], |row| {
            Ok(SessionAgentRow {
                agent: row.get(0)?,
                is_current: row.get(1)?,
                conversation_id: row.get(2)?,
                transcript_path: row.get(3)?,
                read_to: row.get::<_, i64>(4)?.max(0) as u64,
                limited_at_ms: row.get(5)?,
                limited_until_ms: row.get(6)?,
                model: row.get(7)?,
                effort: row.get(8)?,
            })
        })?;
        rows.collect()
    }

    /// When `agent` last said in any session that its limit is reached, and
    /// until when.
    pub fn agent_limit(&self, agent: &str) -> Result<Option<(i64, Option<i64>)>, rusqlite::Error> {
        let sql = "SELECT limited_at_ms, limited_until_ms FROM session_agents
             WHERE agent = ?1 AND limited_at_ms IS NOT NULL
             ORDER BY limited_at_ms DESC LIMIT 1";
        let read = |row: &rusqlite::Row<'_>| Ok((row.get(0)?, row.get(1)?));
        self.conn.query_row(sql, [agent], read).optional()
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{make_repo, make_workspace};
    use super::*;

    #[test]
    fn a_model_is_kept_only_where_somebody_chose_one() {
        let db = Database::open_in_memory().unwrap();
        db.insert_repository(&make_repo("r1", "/repo", "repo"))
            .unwrap();
        db.insert_workspace(&make_workspace("w1", "r1", "one"))
            .unwrap();
        let id = db.create_chat_session("w1").unwrap().id;
        db.set_session_agent(&id, "codex").unwrap();
        let chosen = || {
            let row = db.session_agents(&id).unwrap().remove(0);
            (row.model, row.effort)
        };
        db.agent_uses_model(&id, "codex", "a", Some("low")).unwrap();
        assert_eq!(chosen(), (None, None));
        db.choose_agent_model(&id, "codex", "b", Some("high"))
            .unwrap();
        assert_eq!(chosen(), (Some("b".into()), Some("high".into())));
        db.agent_uses_model(&id, "codex", "c", None).unwrap();
        assert_eq!(chosen(), (Some("c".into()), Some("high".into())));
        assert_eq!(db.session_agent(&id).unwrap().as_deref(), Some("codex"));
    }

    #[test]
    fn a_session_is_claudes_until_another_agent_holds_it() {
        let db = Database::open_in_memory().unwrap();
        db.insert_repository(&make_repo("r", "/r", "r")).unwrap();
        db.insert_workspace(&make_workspace("w", "r", "w")).unwrap();
        let id = db.create_chat_session("w").unwrap().id;
        assert_eq!(db.session_agent(&id).unwrap(), None);
        // What is noted of an agent does not hand the session to it.
        db.save_agent_limit(&id, "claude", Some(5), Some(9))
            .unwrap();
        assert_eq!(db.session_agent(&id).unwrap(), None);

        db.set_session_agent(&id, "codex").unwrap();
        let place = (Some("/c1.jsonl"), 12);
        db.save_agent_conversation(&id, "codex", "c1", place)
            .unwrap();
        db.save_agent_conversation(&id, "claude", "own", (None, 0))
            .unwrap();
        assert_eq!(db.session_agent(&id).unwrap().as_deref(), Some("codex"));
        db.set_session_agent(&id, "claude").unwrap();
        assert_eq!(db.session_agent(&id).unwrap().as_deref(), Some("claude"));
        db.set_session_agent(&id, "codex").unwrap();
        assert_eq!(db.session_agent(&id).unwrap().as_deref(), Some("codex"));
        let mut all = db.session_agents(&id).unwrap();
        all.sort_by(|a, b| a.agent.cmp(&b.agent));
        let known: Vec<_> = all
            .iter()
            .map(|row| row.conversation_id.as_deref())
            .collect();
        assert_eq!(known, [Some("own"), Some("c1")]);
        let codex = &all[1];
        assert_eq!((codex.transcript_path.as_deref(), codex.read_to), place);
        assert_eq!(db.agent_limit("claude").unwrap(), Some((5, Some(9))));
        db.save_agent_limit(&id, "claude", None, None).unwrap();
        assert_eq!(db.agent_limit("claude").unwrap(), None);

        // It goes with the session.
        db.conn.execute("DELETE FROM chat_sessions", []).unwrap();
        assert_eq!(db.session_agents(&id).unwrap(), []);
    }
}
