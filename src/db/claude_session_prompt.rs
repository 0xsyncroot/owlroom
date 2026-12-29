//! What people sent to native Claude sessions.

use rusqlite::{OptionalExtension, params};

use super::Database;
use crate::model::{ClaudeLastPrompt, ClaudePromptSender, ClaudeSessionPrompt};

impl Database {
    /// Returns the id of the new row. Ids grow with every prompt.
    pub fn add_claude_session_prompt(
        &self,
        chat_session_id: &str,
        prompt: &ClaudePromptSender,
    ) -> Result<i64, rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO claude_session_prompts
                 (chat_session_id, sent_at_ms, sender_name, sender_role, text,
                  prompt_id, from_host, sender_pairing)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                chat_session_id,
                prompt.sent_at_ms,
                prompt.name,
                prompt.role,
                prompt.text,
                prompt.prompt_id,
                prompt.from_host,
                prompt.pairing
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Who sent the prompts of a session between two times, at most `limit`
    /// of them.
    pub fn claude_prompt_senders(
        &self,
        chat_session_id: &str,
        (from_ms, to_ms): (i64, i64),
        limit: u32,
    ) -> Result<Vec<ClaudePromptSender>, rusqlite::Error> {
        let mut query = self.conn.prepare(
            "SELECT prompt_id, sent_at_ms, sender_name, sender_role, from_host, text,
                    sender_pairing
             FROM claude_session_prompts
             WHERE chat_session_id IN (
                     SELECT ?1 UNION
                     SELECT other.id FROM chat_sessions me
                     JOIN chat_sessions other ON other.session_id = me.session_id
                     WHERE me.id = ?1)
                 AND sent_at_ms BETWEEN ?2 AND ?3
             ORDER BY id DESC LIMIT ?4",
        )?;
        let rows = query.query_map(params![chat_session_id, from_ms, to_ms, limit], |row| {
            Ok(ClaudePromptSender {
                prompt_id: row.get(0)?,
                sent_at_ms: row.get(1)?,
                name: row.get(2)?,
                role: row.get(3)?,
                from_host: row.get(4)?,
                text: row.get(5)?,
                pairing: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    /// When the session was made. What its conversation has from before that
    /// was written elsewhere.
    pub fn chat_session_made_ms(&self, id: &str) -> Result<Option<i64>, rusqlite::Error> {
        let sql = "SELECT CAST(strftime('%s', created_at) AS INTEGER) * 1000
                   FROM chat_sessions WHERE id = ?1";
        let made = self.conn.query_row(sql, params![id], |row| row.get(0));
        Ok(made.optional()?.flatten())
    }

    /// Remember where the transcript of a session's conversation is.
    pub fn save_claude_transcript(
        &self,
        chat_session_id: &str,
        claude_session_id: &str,
        path: &str,
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO claude_session_transcripts (chat_session_id, claude_session_id, path)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(chat_session_id) DO UPDATE SET
                 claude_session_id = excluded.claude_session_id, path = excluded.path",
            params![chat_session_id, claude_session_id, path],
        )?;
        Ok(())
    }

    /// `None` when the session has another conversation now.
    pub fn claude_transcript_of(
        &self,
        chat_session_id: &str,
        claude_session_id: &str,
    ) -> Result<Option<String>, rusqlite::Error> {
        self.conn
            .query_row(
                "SELECT path FROM claude_session_transcripts
                 WHERE chat_session_id = ?1 AND claude_session_id = ?2",
                params![chat_session_id, claude_session_id],
                |row| row.get(0),
            )
            .optional()
    }

    /// The newest `limit` prompts before `before_id`, oldest first.
    pub fn list_claude_session_prompts(
        &self,
        chat_session_id: &str,
        before_id: Option<i64>,
        limit: u32,
    ) -> Result<Vec<ClaudeSessionPrompt>, rusqlite::Error> {
        let mut query = self.conn.prepare(
            "SELECT id, sent_at_ms, sender_name, sender_role, text, from_host
             FROM claude_session_prompts
             WHERE chat_session_id = ?1 AND id < ?2
             ORDER BY id DESC LIMIT ?3",
        )?;
        let before = before_id.unwrap_or(i64::MAX);
        let rows = query.query_map(params![chat_session_id, before, limit], read)?;
        let mut prompts = rows.collect::<Result<Vec<_>, _>>()?;
        prompts.reverse();
        Ok(prompts)
    }

    /// The newest prompt of each workspace that has one.
    pub fn last_claude_prompts(&self) -> Result<Vec<ClaudeLastPrompt>, rusqlite::Error> {
        let mut query = self.conn.prepare(
            "SELECT s.workspace_id, p.sent_at_ms, p.sender_name, p.sender_role,
                    substr(p.text, 1, 300)
             FROM claude_session_prompts p JOIN chat_sessions s ON s.id = p.chat_session_id
             WHERE p.id IN (
                 SELECT max(p2.id) FROM claude_session_prompts p2
                 JOIN chat_sessions s2 ON s2.id = p2.chat_session_id
                 GROUP BY s2.workspace_id
             )",
        )?;
        let rows = query.query_map([], |row| {
            Ok(ClaudeLastPrompt {
                workspace_id: row.get(0)?,
                sent_at_ms: row.get(1)?,
                name: row.get(2)?,
                role: row.get(3)?,
                text: row.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// The `limit` prompts a session began with.
    pub fn first_claude_session_prompts(
        &self,
        chat_session_id: &str,
        limit: u32,
    ) -> Result<Vec<ClaudeSessionPrompt>, rusqlite::Error> {
        let mut query = self.conn.prepare(
            "SELECT id, sent_at_ms, sender_name, sender_role, text, from_host
             FROM claude_session_prompts WHERE chat_session_id = ?1 ORDER BY id LIMIT ?2",
        )?;
        query
            .query_map(params![chat_session_id, limit], read)?
            .collect()
    }
}

fn read(row: &rusqlite::Row) -> Result<ClaudeSessionPrompt, rusqlite::Error> {
    Ok(ClaudeSessionPrompt {
        id: row.get(0)?,
        sent_at_ms: row.get(1)?,
        name: row.get(2)?,
        role: row.get(3)?,
        text: row.get(4)?,
        from_host: row.get(5)?,
        color: None,
    })
}

#[cfg(test)]
mod tests {
    use crate::db::test_support::setup_db_with_workspace;
    use crate::model::ClaudePromptSender;

    fn sent(sent_at_ms: i64, (name, role): (&str, &str), text: &str) -> ClaudePromptSender {
        ClaudePromptSender {
            sent_at_ms,
            name: name.into(),
            role: role.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn pages_come_newest_first_and_read_oldest_first() {
        let db = setup_db_with_workspace();
        let one = db.create_chat_session("w1").unwrap().id;
        let other = db.create_chat_session("w1").unwrap().id;
        let mut ids = Vec::new();
        for n in 0..5 {
            let who = ("Mai", "BA");
            ids.push(
                db.add_claude_session_prompt(&one, &sent(n, who, &format!("câu {n}\n")))
                    .unwrap(),
            );
            db.add_claude_session_prompt(&other, &sent(n, ("", ""), "x"))
                .unwrap();
        }
        let page = |before, limit| {
            let page = db.list_claude_session_prompts(&one, before, limit);
            page.unwrap().iter().map(|p| p.id).collect::<Vec<_>>()
        };
        assert_eq!(page(None, 2), ids[3..]);
        assert_eq!(page(Some(ids[3]), 2), ids[1..3]);
        assert_eq!(page(Some(ids[1]), 100), ids[..1]);
        let first = &db.list_claude_session_prompts(&one, None, 9).unwrap()[0];
        assert_eq!(
            serde_json::to_value(first).unwrap(),
            serde_json::json!({
                "id": ids[0], "sent_at_ms": 0, "name": "Mai", "role": "BA", "color": null,
                "text": "câu 0\n",
            })
        );
    }

    #[test]
    fn a_workspace_has_the_last_prompt_of_all_its_sessions() {
        let db = setup_db_with_workspace();
        assert!(db.last_claude_prompts().unwrap().is_empty());
        let one = db.create_chat_session("w1").unwrap().id;
        let two = db.create_chat_session("w1").unwrap().id;
        for (id, at, name) in [(&one, 1, "Mai"), (&two, 2, "Lan"), (&one, 3, "Thao")] {
            db.add_claude_session_prompt(id, &sent(at, (name, "BA"), &"đ".repeat(400)))
                .unwrap();
        }
        let last = db.last_claude_prompts().unwrap();
        assert_eq!(last.len(), 1);
        assert_eq!((&*last[0].workspace_id, last[0].sent_at_ms), ("w1", 3));
        assert_eq!(last[0].name, "Thao");
        assert_eq!(last[0].text.chars().count(), 300);
    }

    #[test]
    fn prompts_go_with_their_session() {
        let db = setup_db_with_workspace();
        let id = db.create_chat_session("w1").unwrap().id;
        db.add_claude_session_prompt(&id, &sent(1, ("Mai", ""), "x"))
            .unwrap();
        db.conn
            .execute("DELETE FROM chat_sessions WHERE id = ?1", [&id])
            .unwrap();
        let left = db.list_claude_session_prompts(&id, None, 9).unwrap();
        assert!(left.is_empty());
        let lost = db.add_claude_session_prompt("gone", &sent(1, ("Mai", ""), "secret words"));
        assert!(!lost.unwrap_err().to_string().contains("secret"));
    }

    #[test]
    fn sessions_with_the_same_conversation_know_its_senders() {
        let db = setup_db_with_workspace();
        let [old, new, other] = [(); 3].map(|()| db.create_chat_session("w1").unwrap().id);
        for (id, claude_id) in [(&old, "c1"), (&new, "c1"), (&other, "c2")] {
            db.save_chat_session_state(id, claude_id, 0).unwrap();
        }
        for (id, name) in [(&old, "Mai"), (&new, "An"), (&other, "Lan")] {
            db.add_claude_session_prompt(id, &sent(2, (name, ""), "x"))
                .unwrap();
        }
        let names = |id: &str| {
            let found = db.claude_prompt_senders(id, (1, 8), 9).unwrap();
            found.into_iter().map(|one| one.name).collect::<Vec<_>>()
        };
        assert_eq!(names(&new), ["An", "Mai"]);
        assert_eq!(names(&other), ["Lan"]);
        let now = chrono::Utc::now().timestamp_millis();
        let made = db.chat_session_made_ms(&new).unwrap().unwrap();
        assert!((now - 60_000..=now).contains(&made), "{made} {now}");
        assert_eq!(db.chat_session_made_ms("gone").unwrap(), None);
    }

    #[test]
    fn a_prompt_and_its_transcript_can_be_found_again() {
        let db = setup_db_with_workspace();
        let id = db.create_chat_session("w1").unwrap().id;
        let old = sent(1, ("Old", "BA"), "x");
        let new = ClaudePromptSender {
            prompt_id: Some("p1".into()),
            from_host: true,
            ..sent(2, ("Mai", "BA"), "x")
        };
        db.add_claude_session_prompt(&id, &old).unwrap();
        db.add_claude_session_prompt(&id, &new).unwrap();
        let late = sent(9, ("Late", "BA"), "x");
        db.add_claude_session_prompt(&id, &late).unwrap();
        let found = db.claude_prompt_senders(&id, (1, 8), 9).unwrap();
        let seen = found
            .iter()
            .map(|p| (p.name.as_str(), p.prompt_id.as_deref(), p.from_host));
        let expected = [("Mai", Some("p1"), true), ("Old", None, false)];
        assert_eq!(seen.collect::<Vec<_>>(), expected);

        db.save_claude_transcript(&id, "c1", "/a").unwrap();
        db.save_claude_transcript(&id, "c2", "/b").unwrap();
        assert_eq!(db.claude_transcript_of(&id, "c1").unwrap(), None);
        let path = db.claude_transcript_of(&id, "c2").unwrap();
        assert_eq!(path.as_deref(), Some("/b"));
        db.conn
            .execute("DELETE FROM chat_sessions WHERE id = ?1", [&id])
            .unwrap();
        assert_eq!(db.claude_transcript_of(&id, "c2").unwrap(), None);
    }
}
