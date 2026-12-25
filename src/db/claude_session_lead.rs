//! Lead sessions and the ones they open.

use rusqlite::{OptionalExtension, Row, params};

use super::Database;
use crate::model::{ChatSession, ClaudeSessionHome};

const HOMES: &str = "
    SELECT s.id, s.workspace_id, w.repository_id, s.parent_session_id, s.is_lead, s.claude_name
      FROM chat_sessions s JOIN workspaces w ON w.id = s.workspace_id";

fn read(row: &Row) -> rusqlite::Result<(String, ClaudeSessionHome)> {
    let home = ClaudeSessionHome {
        workspace_id: row.get(1)?,
        repository_id: row.get(2)?,
        parent_session_id: row.get(3)?,
        is_lead: row.get(4)?,
        claude_name: row.get(5)?,
    };
    Ok((row.get(0)?, home))
}

impl Database {
    pub fn claude_session_home(
        &self,
        id: &str,
    ) -> Result<Option<ClaudeSessionHome>, rusqlite::Error> {
        let query = format!("{HOMES} WHERE s.id = ?1");
        let found = self.conn.query_row(&query, [id], read).optional()?;
        Ok(found.map(|(_, home)| home))
    }

    /// The sessions in use of a workspace, or of a whole project.
    pub fn claude_session_homes(
        &self,
        workspace_id: Option<&str>,
        repository_id: Option<&str>,
    ) -> Result<Vec<(String, ClaudeSessionHome)>, rusqlite::Error> {
        let mut query = self.conn.prepare(&format!(
            "{HOMES} WHERE s.status = 'active' AND (?1 IS NULL OR s.workspace_id = ?1)
             AND (?2 IS NULL OR w.repository_id = ?2) ORDER BY s.rowid"
        ))?;
        let rows = query.query_map([workspace_id, repository_id], read)?;
        rows.collect()
    }

    /// The sessions with a name for each other, also archived ones.
    pub fn named_session_homes(&self) -> Result<Vec<(String, ClaudeSessionHome)>, rusqlite::Error> {
        let query = format!("{HOMES} WHERE s.claude_name IS NOT NULL ORDER BY s.rowid");
        let mut query = self.conn.prepare(&query)?;
        query.query_map([], read)?.collect()
    }

    pub fn workspace_ids(&self, repository_id: &str) -> Result<Vec<String>, rusqlite::Error> {
        let mut query = self
            .conn
            .prepare("SELECT id FROM workspaces WHERE repository_id = ?1")?;
        query
            .query_map([repository_id], |row| row.get(0))?
            .collect()
    }

    /// What the session `lead` opened belongs to nobody from now on. Returns
    /// it as it was.
    pub fn release_sessions_opened_by(
        &self,
        lead: &str,
    ) -> Result<Vec<(String, ClaudeSessionHome)>, rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        let query = format!("{HOMES} WHERE s.parent_session_id = ?1 ORDER BY s.rowid");
        let children = self
            .conn
            .prepare(&query)?
            .query_map([lead], read)?
            .collect::<Result<Vec<_>, _>>()?;
        self.conn.execute(
            "UPDATE chat_sessions SET parent_session_id = NULL WHERE parent_session_id = ?1",
            [lead],
        )?;
        tx.commit()?;
        Ok(children)
    }

    /// The names that Claude sessions of this machine have for each other.
    pub fn claude_names(&self) -> Result<Vec<String>, rusqlite::Error> {
        let mut query = self
            .conn
            .prepare("SELECT claude_name FROM chat_sessions WHERE claude_name IS NOT NULL")?;
        query.query_map([], |row| row.get(0))?.collect()
    }

    /// Other Claude sessions call the session `id` `name` from now on.
    pub fn set_claude_name(&self, id: &str, name: &str) -> Result<(), rusqlite::Error> {
        let query = "UPDATE chat_sessions SET claude_name = ?2 WHERE id = ?1";
        self.conn.execute(query, [id, name])?;
        Ok(())
    }

    /// Add a session that other Claude sessions call `name`: a lead, or one
    /// that the lead `parent` opens.
    pub fn create_named_session(
        &self,
        workspace_id: &str,
        name: &str,
        parent: Option<&str>,
    ) -> Result<ChatSession, rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        let session = self.create_chat_session(workspace_id)?;
        // It has its name from the start, so nothing names it later.
        self.conn.execute(
            "UPDATE chat_sessions SET name = ?2, name_edited = 1, claude_name = ?2,
                    parent_session_id = ?3, is_lead = ?4
             WHERE id = ?1",
            params![session.id, name, parent, parent.is_none()],
        )?;
        let session = self.get_chat_session(&session.id)?;
        tx.commit()?;
        session.ok_or(rusqlite::Error::QueryReturnedNoRows)
    }
}

#[cfg(test)]
mod tests {
    use crate::db::test_support::setup_db_with_workspace;

    #[test]
    fn a_lead_and_what_it_opened() {
        let db = setup_db_with_workspace();
        let plain = db.create_chat_session("w1").unwrap();
        let lead = db.create_named_session("w1", "Lead", None).unwrap();
        let child = db
            .create_named_session("w1", "Analysis", Some(&lead.id))
            .unwrap();
        assert!(lead.is_lead && lead.parent_session_id.is_none());
        assert!(!child.is_lead && child.name_edited);
        assert_eq!(child.parent_session_id, Some(lead.id.clone()));
        assert_eq!(child.claude_name.as_deref(), Some("Analysis"));
        assert_eq!(plain.claude_name, None);
        assert_eq!(db.claude_names().unwrap(), ["Lead", "Analysis"]);

        let home = db.claude_session_home(&child.id).unwrap().unwrap();
        assert_eq!(home.parent_session_id, Some(lead.id.clone()));
        let of_project = db.claude_session_homes(None, Some(&home.repository_id));
        assert_eq!(
            of_project.unwrap().len(),
            db.claude_session_homes(Some("w1"), None).unwrap().len()
        );
        assert!(
            db.claude_session_homes(Some("other"), None)
                .unwrap()
                .is_empty()
        );
        assert!(db.claude_session_home("other").unwrap().is_none());

        // Without its lead it is a session like any other.
        db.conn
            .execute("DELETE FROM chat_sessions WHERE id = ?1", [&lead.id])
            .unwrap();
        let child = db.get_chat_session(&child.id).unwrap().unwrap();
        assert_eq!((child.parent_session_id, child.is_lead), (None, false));
    }
}
