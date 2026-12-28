//! Who did and decided what in native Claude sessions. Entries are added and
//! read, never changed: there is no other call here on purpose.

use rusqlite::{OptionalExtension, Row, params, params_from_iter, types::Value};

use super::Database;
use crate::model::{ClaudeSessionEvent, ClaudeSessionEventRow};

/// Messages have a table of their own: `m12` is one, `e7` an event.
const ENTRIES: &str = "
    SELECT 'm' || id AS entry, 0 AS source, id, chat_session_id, sent_at_ms AS at_ms,
           'message' AS kind, NULLIF(sender_name, '') AS who_name,
           NULLIF(sender_role, '') AS who_role, from_host, sender_pairing AS who_pairing,
           text, NULL AS detail, prompt_id
      FROM claude_session_prompts WHERE chat_session_id IN (SELECT value FROM ids)
    UNION ALL
    SELECT 'e' || id, 1, id, chat_session_id, at_ms,
           kind, who_name, who_role, from_host, who_pairing, text, detail, prompt_id
      FROM claude_session_events WHERE chat_session_id IN (SELECT value FROM ids)";

fn read(row: &Row) -> rusqlite::Result<ClaudeSessionEventRow> {
    Ok(ClaudeSessionEventRow {
        id: row.get("entry")?,
        chat_session_id: row.get("chat_session_id")?,
        event: ClaudeSessionEvent {
            at_ms: row.get("at_ms")?,
            kind: row.get("kind")?,
            who_name: row.get("who_name")?,
            who_role: row.get("who_role")?,
            from_host: row.get("from_host")?,
            pairing: row.get("who_pairing")?,
            text: row.get("text")?,
            detail: row.get("detail")?,
            prompt_id: row.get("prompt_id")?,
        },
    })
}

impl Database {
    /// Returns the id of the entry, as [`Self::list_claude_session_events`]
    /// has it.
    pub fn add_claude_session_event(
        &self,
        chat_session_id: &str,
        event: &ClaudeSessionEvent,
    ) -> Result<String, rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO claude_session_events
                 (chat_session_id, at_ms, kind, who_name, who_role, from_host, text, detail,
                  prompt_id, who_pairing)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                chat_session_id,
                event.at_ms,
                event.kind,
                event.who_name,
                event.who_role,
                event.from_host,
                event.text,
                event.detail,
                event.prompt_id,
                event.pairing
            ],
        )?;
        Ok(format!("e{}", self.conn.last_insert_rowid()))
    }

    /// The newest `limit` entries of these sessions before the entry
    /// `before`, oldest first. Messages are among them.
    pub fn list_claude_session_events(
        &self,
        chat_session_ids: &[String],
        before: Option<&str>,
        limit: u32,
    ) -> Result<Vec<ClaudeSessionEventRow>, rusqlite::Error> {
        let (at_ms, source, id) = match before {
            None => (i64::MAX, i64::MAX, i64::MAX),
            // Unknown: it went with its session.
            Some(entry) => match self.place_of_event(entry)? {
                Some(place) => place,
                None => return Ok(Vec::new()),
            },
        };
        let marks = vec!["(?)"; chat_session_ids.len()].join(",");
        if marks.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = self.conn.prepare(&format!(
            "WITH ids(value) AS (VALUES {marks}) SELECT * FROM ({ENTRIES})
             WHERE (at_ms, source, id) < (?, ?, ?)
             ORDER BY at_ms DESC, source DESC, id DESC LIMIT ?"
        ))?;
        let ids = chat_session_ids.iter().map(|id| Value::Text(id.clone()));
        let rest = [at_ms, source, id, i64::from(limit)].map(Value::Integer);
        let rows = query.query_map(params_from_iter(ids.chain(rest)), read)?;
        let mut rows = rows.collect::<Result<Vec<_>, _>>()?;
        rows.reverse();
        Ok(rows)
    }

    /// The sessions that this one opened, oldest first.
    pub fn sessions_opened_by(&self, id: &str) -> Result<Vec<String>, rusqlite::Error> {
        let mut query = self
            .conn
            .prepare("SELECT id FROM chat_sessions WHERE parent_session_id = ?1 ORDER BY rowid")?;
        query.query_map([id], |row| row.get(0))?.collect()
    }

    fn place_of_event(&self, entry: &str) -> Result<Option<(i64, i64, i64)>, rusqlite::Error> {
        let (source, table, time) = match entry.get(..1) {
            Some("m") => (0, "claude_session_prompts", "sent_at_ms"),
            Some("e") => (1, "claude_session_events", "at_ms"),
            _ => return Ok(None),
        };
        let Ok(id) = entry[1..].parse::<i64>() else {
            return Ok(None);
        };
        let query = format!("SELECT {time} FROM {table} WHERE id = ?1");
        let at_ms = self.conn.query_row(&query, [id], |row| row.get(0));
        Ok(at_ms.optional()?.map(|at_ms| (at_ms, source, id)))
    }
}

#[cfg(test)]
mod tests {
    use crate::db::test_support::setup_db_with_workspace;
    use crate::model::{ClaudePromptSender, ClaudeSessionEvent};

    fn event(at_ms: i64, kind: &str) -> ClaudeSessionEvent {
        ClaudeSessionEvent {
            at_ms,
            kind: kind.into(),
            who_name: Some("Mai".into()),
            who_role: Some("BA".into()),
            text: "Refund".into(),
            ..Default::default()
        }
    }

    #[test]
    fn events_and_messages_are_one_list_in_time_order() {
        let db = setup_db_with_workspace();
        let one = db.create_chat_session("w1").unwrap().id;
        let two = db.create_chat_session("w1").unwrap().id;
        let message = |id: &str, sent_at_ms| {
            let prompt = ClaudePromptSender {
                sent_at_ms,
                name: "Hieu".into(),
                text: "words".into(),
                ..Default::default()
            };
            db.add_claude_session_prompt(id, &prompt).unwrap();
        };
        db.add_claude_session_event(&one, &event(30, "answer"))
            .unwrap();
        message(&one, 10);
        message(&one, 30);
        db.add_claude_session_event(&two, &event(20, "tag"))
            .unwrap();
        // Written late: it happened before.
        db.add_claude_session_event(&one, &event(15, "left"))
            .unwrap();
        let list = |ids: &[&String], before: Option<&str>, limit| {
            let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
            db.list_claude_session_events(&ids, before, limit).unwrap()
        };
        let kinds = |ids: &[&String], before, limit| {
            let rows = list(ids, before, limit);
            let kinds: Vec<_> = rows.into_iter().map(|row| row.event.kind).collect();
            kinds.join(" ")
        };
        assert_eq!(kinds(&[&one], None, 9), "message left message answer");
        assert_eq!(
            kinds(&[&one, &two], None, 9),
            "message left tag message answer"
        );
        // Page by page, nothing twice and nothing left out.
        let last = list(&[&one, &two], None, 2);
        assert_eq!(last[0].event.who_name.as_deref(), Some("Hieu"));
        assert_eq!(kinds(&[&one, &two], Some(&last[0].id), 2), "left tag");
        assert_eq!(list(&[], None, 9), []);
        for unknown in ["", "e", "x1", "e99", "é1"] {
            assert_eq!(list(&[&one], Some(unknown), 9), [], "{unknown}");
        }
    }

    #[test]
    fn they_go_with_their_session_and_say_nothing_in_errors() {
        let db = setup_db_with_workspace();
        let id = db.create_chat_session("w1").unwrap().id;
        db.add_claude_session_event(&id, &event(1, "tag")).unwrap();
        db.conn
            .execute("DELETE FROM chat_sessions WHERE id = ?1", [&id])
            .unwrap();
        let left = db.list_claude_session_events(&[id], None, 9);
        assert_eq!(left.unwrap(), []);
        let lost = db.add_claude_session_event("gone", &event(1, "tag"));
        assert!(!lost.unwrap_err().to_string().contains("Refund"));
    }
}
