//! Sessions that go on from the conversation of another one.

use rusqlite::params;

use super::Database;
use crate::fork::FORK_COPIED_SESSION_SETTING_PREFIXES;
use crate::model::ChatSession;
use crate::session_dirs;

/// Of a fork without a conversation of its own: Claude's id for the one it
/// will have. Its row still has that of the original.
fn key(id: &str) -> String {
    format!("claude_fork:{id}")
}

/// Of every fork: the session it was made from.
fn original_key(id: &str) -> String {
    format!("claude_fork_original:{id}")
}

/// Of a fork: the title Claude gave the conversation of the original.
fn title_key(id: &str) -> String {
    format!("claude_fork_title:{id}")
}

impl Database {
    /// Add a session next to `original`, with its conversation so far. It is
    /// nobody's child. `made` gets its id before anyone can see it.
    pub fn create_claude_fork(
        &self,
        original: &ChatSession,
        name: &str,
        made: impl FnOnce(&str),
    ) -> Result<ChatSession, rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        let id = self.create_chat_session(&original.workspace_id)?.id;
        self.conn.execute(
            "UPDATE chat_sessions SET name = ?2, session_id = ?3, turn_count = ?4
             WHERE id = ?1",
            params![id, name, original.session_id, original.turn_count],
        )?;
        self.set_chat_session_cli_invocation(&id, "claude")?;
        // Who sent what is known by these.
        self.conn.execute(
            "INSERT INTO claude_session_prompts
                 (chat_session_id, sent_at_ms, sender_name, sender_role, text, prompt_id,
                  from_host, sender_pairing)
             SELECT ?1, sent_at_ms, sender_name, sender_role, text, prompt_id,
                    from_host, sender_pairing
               FROM claude_session_prompts WHERE chat_session_id = ?2 ORDER BY id",
            params![id, original.id],
        )?;
        self.conn.execute(
            "INSERT INTO claude_session_transcripts (chat_session_id, claude_session_id, path)
             SELECT ?1, claude_session_id, path
               FROM claude_session_transcripts WHERE chat_session_id = ?2",
            params![id, original.id],
        )?;
        let copied = FORK_COPIED_SESSION_SETTING_PREFIXES.iter();
        for prefix in copied.chain([&session_dirs::SETTING_KEY_PREFIX]) {
            if let Some(value) = self.get_app_setting(&format!("{prefix}{}", original.id))? {
                self.set_app_setting(&format!("{prefix}{id}"), &value)?;
            }
        }
        self.set_app_setting(&key(&id), &uuid::Uuid::new_v4().to_string())?;
        self.set_app_setting(&original_key(&id), &original.id)?;
        let session = self.get_chat_session(&id)?;
        made(&id);
        tx.commit()?;
        session.ok_or(rusqlite::Error::QueryReturnedNoRows)
    }

    /// The id Claude will give the conversation of this fork. `None` when it
    /// has one, and when it is no fork.
    pub fn claude_fork_id(&self, id: &str) -> Result<Option<String>, rusqlite::Error> {
        self.get_app_setting(&key(id))
    }

    /// What `id` was forked from. `None` when it is no fork.
    pub fn claude_fork_original(&self, id: &str) -> Result<Option<String>, rusqlite::Error> {
        self.get_app_setting(&original_key(id))
    }

    /// The title that the original of this fork had, as far as is known.
    pub fn claude_fork_title(&self, id: &str) -> Result<Option<String>, rusqlite::Error> {
        self.get_app_setting(&title_key(id))
    }

    pub fn save_claude_fork_title(&self, id: &str, title: &str) -> Result<(), rusqlite::Error> {
        self.set_app_setting(&title_key(id), title)
    }

    /// It has a conversation of its own now.
    pub fn claude_fork_began(&self, id: &str) -> Result<(), rusqlite::Error> {
        self.delete_app_setting(&key(id))
    }
}

#[cfg(test)]
mod tests {
    use crate::db::test_support::setup_db_with_workspace;
    use crate::model::ClaudePromptSender;

    #[test]
    fn a_fork_has_what_its_original_had() {
        let db = setup_db_with_workspace();
        let id = db.create_chat_session("w1").unwrap().id;
        db.save_chat_session_state(&id, "c1", 3).unwrap();
        db.save_claude_transcript(&id, "c1", "/a/c1.jsonl").unwrap();
        db.set_app_setting(&format!("model:{id}"), "opus").unwrap();
        let mut sent = ClaudePromptSender {
            sent_at_ms: 1,
            name: "Mai".into(),
            text: "Hi".into(),
            prompt_id: Some("p1".into()),
            pairing: "a1b2".into(),
            ..Default::default()
        };
        db.add_claude_session_prompt(&id, &sent).unwrap();
        let original = db.get_chat_session(&id).unwrap().unwrap();
        let fork = db.create_claude_fork(&original, "Tax (fork)", |_| {});
        let fork = fork.unwrap();

        assert_eq!(
            (fork.name.as_str(), fork.name_edited),
            ("Tax (fork)", false)
        );
        assert_eq!(fork.parent_session_id, None);
        assert_eq!(
            (fork.session_id.as_deref(), fork.turn_count),
            (Some("c1"), 3)
        );
        assert!(!fork.is_lead && fork.claude_name.is_none());
        let model = db.get_app_setting(&format!("model:{}", fork.id));
        assert_eq!(model.unwrap().as_deref(), Some("opus"));
        let path = db.claude_transcript_of(&fork.id, "c1").unwrap();
        assert_eq!(path.as_deref(), Some("/a/c1.jsonl"));
        sent.text = "Later".into();
        db.add_claude_session_prompt(&id, &sent).unwrap();
        let prompts = db.list_claude_session_prompts(&fork.id, None, 9).unwrap();
        assert_eq!(prompts.len(), 1);
        assert_eq!(
            (prompts[0].name.as_str(), prompts[0].text.as_str()),
            ("Mai", "Hi")
        );

        assert!(db.claude_fork_id(&id).unwrap().is_none());
        assert!(db.claude_fork_id(&fork.id).unwrap().is_some());
        assert!(db.claude_fork_original(&id).unwrap().is_none());
        let from = db.claude_fork_original(&fork.id).unwrap();
        assert_eq!(from.as_deref(), Some(&*id));
        db.claude_fork_began(&fork.id).unwrap();
        assert!(db.claude_fork_id(&fork.id).unwrap().is_none());
    }
}
