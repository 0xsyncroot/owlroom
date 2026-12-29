//! Where the conversation of a session goes on when another agent takes over.
//!
//! The first time it moves into a file of its own, see [`super::record`].
//! What Claude has written so far stays as it was.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::super::fork;
use super::super::launch::{self, SessionStart};
use super::super::offers::ModelChoice;
use super::record::{Record, private};
use super::{OtherRun, SessionAgent, handover, native};
use crate::agent::naming::claude_transcript_path_in;
use crate::db::Database;

const CLAUDE: &str = "claude";
/// Beside the conversation file, in a folder named after it, as Claude Code
/// keeps what belongs to one.
const HANDOVER: &str = "handover.md";

pub struct Seat {
    agent: SessionAgent,
    record: Record,
    config_dir: PathBuf,
    /// The conversation to begin the file with. `None` when it is there.
    from: Option<Option<PathBuf>>,
    /// Its own conversation in this session so far, and the file of it.
    pub(super) own: Option<(String, PathBuf)>,
    /// What a person chose for it in this session.
    pub(super) model: ModelChoice,
    folder: String,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Seat {
    /// `start`: what Claude would open. Changes nothing.
    pub fn of(
        db: &Database,
        id: &str,
        agent: SessionAgent,
        start: &SessionStart,
        dir: &Path,
        config_dir: PathBuf,
    ) -> Result<Self, String> {
        let known = db.session_agents(id).map_err(text)?;
        let row = |agent: &str| known.iter().find(|row| row.agent == agent);
        let folder = launch::real_name(dir).unwrap_or_else(|| dir.to_string_lossy().into());
        let there = |id: &str| launch::transcript_of(dir, id, &config_dir);
        let ours = row(CLAUDE).and_then(|row| row.conversation_id.as_deref());
        let current = start.resume.then(|| there(start.saved_id())).flatten();
        let (record, from) = match current {
            Some(path) if start.fork_of.is_none() && ours == Some(&*start.session_id) => {
                (Record::at(path, start.session_id.clone()), None)
            }
            current => {
                let id = uuid::Uuid::new_v4().to_string();
                let path = claude_transcript_path_in(&config_dir, &folder, &id);
                (Record::at(path, id), Some(current))
            }
        };
        let own = row(agent.id()).and_then(|row| {
            let path = PathBuf::from(row.transcript_path.as_ref()?);
            // It goes on with what it knows only while its file is there.
            let id = row.conversation_id.clone().filter(|_| path.is_file())?;
            Some((id, path))
        });
        let model = row(agent.id()).map(|row| ModelChoice {
            model: row.model.clone(),
            effort: row.effort.clone(),
        });
        Ok(Self {
            agent,
            record,
            config_dir,
            from,
            own,
            model: model.unwrap_or_default(),
            folder,
        })
    }

    /// What only this agent is to read in this session.
    pub(super) fn own_folder(&self) -> PathBuf {
        self.record.path.with_extension("").join(self.agent.id())
    }

    /// What the agent has not seen of the conversation.
    pub(super) fn handover_path(&self) -> PathBuf {
        self.own_folder().join(HANDOVER)
    }

    fn lay_down(&self, handover: Option<&str>) -> std::io::Result<()> {
        let path = self.handover_path();
        let Some(handover) = handover else {
            // An older one says what the agent knows by now.
            let gone = std::fs::remove_file(path);
            return gone.or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            });
        };
        std::fs::create_dir_all(self.own_folder())?;
        let mut options = File::options();
        private(options.write(true).create(true).truncate(true))
            .open(path)?
            .write_all(handover.as_bytes())
    }

    /// Note who goes on, and save it all. The process starts right after. May
    /// block.
    pub fn take(self, db: &Database, id: &str, turns: u32) -> Result<OtherRun, String> {
        let record = &self.record;
        if let Some(from) = &self.from {
            record.begin(from.as_deref()).map_err(text)?;
        }
        native::catch_up(db, id, record, &self.folder)?;
        record.hand_to(self.agent, &self.folder).map_err(text)?;
        let knows = self.own.is_some();
        let handover = handover::for_agent(&record.path, self.agent, knows).map_err(text)?;
        self.lay_down(handover.as_deref()).map_err(text)?;
        let start = SessionStart {
            session_id: record.id.clone(),
            resume: true,
            fork_of: None,
        };
        fork::save(db, id, &start, turns)?;
        db.save_claude_transcript(id, &record.id, &record.path.to_string_lossy())
            .and_then(|()| db.save_agent_conversation(id, CLAUDE, &record.id, (None, 0)))
            .map_err(text)?;
        Ok(OtherRun {
            agent: self.agent,
            record: self.record.path,
            record_id: self.record.id,
            config_dir: self.config_dir,
            own: self.own,
            handover,
            folder: self.folder,
        })
    }
}

/// Claude is about to open the conversation `start` again: note it when
/// another agent went on with it. Does nothing in a session that was Claude's
/// all the time. May block.
pub fn back_to_claude(
    db: &Database,
    id: &str,
    start: &SessionStart,
    dir: &Path,
    config_dir: &Path,
) -> Result<(), String> {
    let known = db.session_agents(id).map_err(text)?;
    let is_ours = known.iter().any(|row| {
        row.agent == CLAUDE && row.conversation_id.as_deref() == Some(&*start.session_id)
    });
    if !is_ours || start.fork_of.is_some() {
        return Ok(());
    }
    let Some(path) = launch::transcript_of(dir, &start.session_id, config_dir) else {
        return Ok(());
    };
    let record = Record::at(path, start.session_id.clone());
    let folder = launch::real_name(dir).unwrap_or_else(|| dir.to_string_lossy().into());
    native::catch_up(db, id, &record, &folder)?;
    let talk = record.hand_to(SessionAgent::Claude, &folder);
    talk.map(|_| ()).map_err(text)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::native;
    use super::*;
    use crate::db::test_support::setup_db_with_workspace;

    struct Rig {
        dir: tempfile::TempDir,
        db: Database,
        id: String,
    }

    impl Rig {
        fn new() -> Self {
            let db = setup_db_with_workspace();
            let id = db.create_chat_session("w1").unwrap().id;
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir(dir.path().join("w")).unwrap();
            Self { dir, db, id }
        }

        fn folder(&self) -> PathBuf {
            self.dir.path().join("w").canonicalize().unwrap()
        }

        fn claude_wrote(&self, id: &str, text: &str) -> PathBuf {
            let folder = self.folder().to_string_lossy().into_owned();
            let path = claude_transcript_path_in(self.dir.path(), &folder, id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let row = json!({"type": "user", "uuid": uuid::Uuid::new_v4().to_string(),
                "sessionId": id, "message": {"role": "user", "content": text}});
            let before = std::fs::read_to_string(&path).unwrap_or_default();
            std::fs::write(&path, format!("{before}{row}\n")).unwrap();
            path
        }

        /// What Claude would open now.
        fn start(&self) -> SessionStart {
            let saved = self.db.get_chat_session(&self.id).unwrap().unwrap();
            SessionStart {
                session_id: saved.session_id.unwrap_or_else(|| "new".into()),
                resume: saved.turn_count > 0,
                fork_of: None,
            }
        }

        fn take(&self, agent: SessionAgent) -> OtherRun {
            let config_dir = self.dir.path().to_path_buf();
            let (start, folder) = (self.start(), self.folder());
            let seat = Seat::of(&self.db, &self.id, agent, &start, &folder, config_dir).unwrap();
            self.db.set_session_agent(&self.id, agent.id()).unwrap();
            seat.take(&self.db, &self.id, 1).unwrap()
        }

        /// As the scribe does it, but the app closes before it wrote it down.
        fn codex_said(&self, text: &str) {
            let path = self.dir.path().join("rollout.jsonl");
            let row = |kind: &str| {
                let said = json!({"type": kind, "message": text});
                format!("{}\n", json!({"type": "event_msg", "payload": said}))
            };
            let before = std::fs::read_to_string(&path).unwrap_or_default();
            let known = self.db.session_agents(&self.id).unwrap();
            let read_to = known.iter().find(|row| row.agent == "codex");
            let read_to = read_to.map_or(0, |row| row.read_to);
            std::fs::write(&path, before + &row("user_message") + &row("agent_message")).unwrap();
            let path = path.to_string_lossy();
            let place = (Some(&*path), read_to);
            let saved = self
                .db
                .save_agent_conversation(&self.id, "codex", "c1", place);
            saved.unwrap();
        }
    }

    #[test]
    fn a_session_goes_to_codex_and_back_and_claudes_own_file_stays() {
        let rig = Rig::new();
        let original = rig.claude_wrote("first", "the code is HERON-42");
        rig.db.save_chat_session_state(&rig.id, "first", 1).unwrap();
        let before = std::fs::read(&original).unwrap();

        let run = rig.take(SessionAgent::Codex);
        assert!(run.handover.unwrap().contains("HERON-42"));
        assert!(run.own.is_none());
        assert_ne!(run.record, original);
        assert_eq!(std::fs::read(&original).unwrap(), before);
        assert_eq!(rig.start().session_id, run.record_id);

        rig.codex_said("the answer is PELICAN-7");
        let start = rig.start();
        rig.db.set_session_agent(&rig.id, "claude").unwrap();
        back_to_claude(&rig.db, &rig.id, &start, &rig.folder(), rig.dir.path()).unwrap();
        let all = std::fs::read_to_string(&run.record).unwrap();
        assert!(all.contains("HERON-42") && all.contains("PELICAN-7"));
        let record = Record::at(run.record.clone(), run.record_id.clone());
        assert!(record.holder().unwrap().is_claude());
        // Once is enough.
        let length = all.len();
        back_to_claude(&rig.db, &rig.id, &start, &rig.folder(), rig.dir.path()).unwrap();
        native::catch_up(&rig.db, &rig.id, &record, "/w").unwrap();
        assert_eq!(std::fs::read(&run.record).unwrap().len(), length);

        // It goes on with what it knows, and gets the rest.
        rig.claude_wrote(&run.record_id, "now it is STORK-1");
        let again = rig.take(SessionAgent::Codex);
        assert_eq!(again.record, run.record);
        assert_eq!(again.own.unwrap().0, "c1");
        let handover = again.handover.unwrap();
        assert!(handover.contains("STORK-1") && !handover.contains("HERON-42"));
    }

    #[test]
    fn a_session_that_was_only_claudes_is_left_alone() {
        let rig = Rig::new();
        let path = rig.claude_wrote("first", "hello");
        rig.db.save_chat_session_state(&rig.id, "first", 1).unwrap();
        let before = std::fs::read(&path).unwrap();
        back_to_claude(
            &rig.db,
            &rig.id,
            &rig.start(),
            &rig.folder(),
            rig.dir.path(),
        )
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(rig.db.session_agents(&rig.id).unwrap().is_empty());
    }

    #[test]
    fn one_without_a_word_goes_over_too() {
        let rig = Rig::new();
        let run = rig.take(SessionAgent::Antigravity);
        assert_eq!(run.handover, None);
        assert!(run.record.is_file());
    }
}
