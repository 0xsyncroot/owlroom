//! What people on other machines may see, kept for the next start of the app.

use std::collections::HashMap;

use rusqlite::params;

use super::Database;
use crate::model::RemoteChoices;

impl Database {
    pub fn remote_choices(&self) -> Result<RemoteChoices, rusqlite::Error> {
        let choices = |table: &str| -> Result<HashMap<String, bool>, rusqlite::Error> {
            let mut query = self.conn.prepare(&format!(
                "SELECT id, remote_shared FROM {table} WHERE remote_shared IS NOT NULL"
            ))?;
            query
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        };
        Ok(RemoteChoices {
            sessions: choices("chat_sessions")?,
            workspaces: choices("workspaces")?,
            projects: choices("repositories")?,
        })
    }

    /// Write only what is different in `now`.
    pub fn save_remote_choices(
        &self,
        before: &RemoteChoices,
        now: &RemoteChoices,
    ) -> Result<(), rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        for (table, before, now) in [
            ("chat_sessions", &before.sessions, &now.sessions),
            ("workspaces", &before.workspaces, &now.workspaces),
            ("repositories", &before.projects, &now.projects),
        ] {
            let mut write = tx.prepare(&format!(
                "UPDATE {table} SET remote_shared = ?2 WHERE id = ?1"
            ))?;
            let new = now.iter().filter(|(id, on)| before.get(*id) != Some(*on));
            for (id, on) in new {
                write.execute(params![id, on])?;
            }
            for id in before.keys().filter(|id| !now.contains_key(*id)) {
                write.execute(params![id, None::<bool>])?;
            }
        }
        tx.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::{make_repo, make_workspace};

    #[test]
    fn only_what_changed_is_written_and_it_goes_with_its_row() {
        let db = Database::open_in_memory().unwrap();
        db.insert_repository(&make_repo("r1", "/tmp/r1", "r1"))
            .unwrap();
        db.insert_workspace(&make_workspace("w1", "r1", "one"))
            .unwrap();
        let [a, b] = [(); 2].map(|()| db.create_chat_session("w1").unwrap().id);
        assert!(db.remote_choices().unwrap().is_empty());

        let mut now = RemoteChoices::default();
        now.projects.insert("r1".into(), true);
        now.workspaces.insert("w1".into(), false);
        now.sessions = [(a.clone(), true), (b.clone(), false)].into();
        db.save_remote_choices(&RemoteChoices::default(), &now)
            .unwrap();
        assert_eq!(db.remote_choices().unwrap(), now);

        let before = now.clone();
        now.workspaces.clear();
        now.sessions.insert(b, true);
        now.sessions.insert("gone".into(), true);
        let writes = db.conn().total_changes();
        db.save_remote_choices(&before, &now).unwrap();
        assert_eq!(db.conn().total_changes() - writes, 2);
        now.sessions.remove("gone");
        assert_eq!(db.remote_choices().unwrap(), now);

        db.delete_workspace("w1").unwrap();
        now.sessions.clear();
        assert_eq!(db.remote_choices().unwrap(), now);
    }
}
