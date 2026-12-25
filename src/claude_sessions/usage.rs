//! What native sessions add to the dashboard: that they ran, their turns and
//! how those ended, the tokens and what they cost at list prices, and the
//! commits made meanwhile.
//!
//! One thread does all of it, and lives only while there is something to do.
//! Claude, the terminals and the app's windows never wait for it. It reads
//! a transcript when a turn is over, from where it stopped the last time.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;

use super::ClaudeHost;
use super::chat::{Transcript, utc};
use super::history::{clean_prompt, is_from_a_person};
use super::hook::HookEvent;
use super::manager::{ClaudeSessions, lock};
use crate::db::Database;
use crate::model::{AgentCommit, EndReason, UsageOwner, UsagePlace};

/// The thread goes when nothing came for this long.
const STAYS: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });
/// Claude may write the end of an answer after it said that the turn is over.
const LATER: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 2_000 });
const GIT_WAIT: Duration = Duration::from_secs(20);
/// Before the app ends.
const LAST_WAIT: Duration = Duration::from_secs(2);

enum Note {
    /// The app starts. What still counts as running is from before.
    AppBegan,
    Began {
        pty_id: u64,
        id: String,
        folder: String,
        runtime: Option<tokio::runtime::Handle>,
        at: String,
    },
    Heard {
        pty_id: u64,
        claude_id: String,
        transcript: Option<Transcript>,
        what: What,
        at: String,
    },
    Ended {
        pty_id: u64,
        at: String,
    },
    Flush(Sender<()>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Conversation,
    TurnBegan { by_a_person: bool },
    TurnOver(EndReason),
}

#[derive(Default)]
struct Notes {
    waiting: VecDeque<Note>,
    /// A thread takes care of them.
    taken: bool,
}

#[derive(Default)]
struct Shared {
    notes: Mutex<Notes>,
    changed: Condvar,
    /// By the id of its terminal. Only the thread uses them.
    runs: Mutex<HashMap<u64, Run>>,
}

/// A process, and the conversation it has now.
struct Run {
    id: String,
    owner: UsageOwner,
    claude_id: Option<String>,
    transcript: Option<Transcript>,
    folder: String,
    /// What `folder` was at when its commits were last looked for.
    commit: Option<String>,
    runtime: Option<tokio::runtime::Handle>,
    /// Its hooks tell when a turn begins and ends.
    has_hooks: bool,
    /// When the turn began that is not over.
    turn: Option<String>,
    /// Later commits were not seen yet.
    looked: String,
    places: HashMap<String, UsagePlace>,
}

#[derive(Default)]
pub(super) struct Bookkeeper(Arc<Shared>);

impl Bookkeeper {
    fn add(&self, host: Arc<dyn ClaudeHost>, note: Note) {
        let mut notes = lock(&self.0.notes);
        notes.waiting.push_back(note);
        if !notes.taken {
            let shared = self.0.clone();
            let started = std::thread::Builder::new()
                .name("claude-usage".into())
                .spawn(move || shared.work(&*host));
            // Without one the next note tries again.
            notes.taken = started.is_ok();
        }
        drop(notes);
        self.0.changed.notify_one();
    }

    pub(super) fn is_working(&self) -> bool {
        lock(&self.0.notes).taken
    }
}

impl ClaudeSessions {
    fn note_usage(&self, note: Note) {
        if let Some(host) = self.host() {
            self.usage.add(host, note);
        }
    }

    pub(super) fn usage_app_began(&self) {
        self.note_usage(Note::AppBegan);
    }

    /// A process is about to start in `folder`.
    pub(super) fn usage_began(&self, id: &str, pty_id: u64, folder: &Path) {
        let folder = folder.to_string_lossy();
        self.note_usage(Note::Began {
            pty_id,
            id: id.to_string(),
            folder: crate::path::strip_verbatim_prefix(&folder).to_string(),
            runtime: self.runtime(),
            at: now(),
        });
    }

    /// Something Claude's hooks said.
    pub(super) fn usage_heard(&self, id: &str, pty_id: u64, event: &HookEvent) {
        let what = match event.event.as_str() {
            "SessionStart" => What::Conversation,
            "UserPromptSubmit" => {
                let prompt = clean_prompt(event.prompt.as_deref().unwrap_or_default());
                let by_a_person = is_from_a_person(&prompt);
                What::TurnBegan { by_a_person }
            }
            "Stop" => What::TurnOver(EndReason::Completed),
            "StopFailure" => What::TurnOver(EndReason::Error),
            "Interrupt" => What::TurnOver(EndReason::Stopped),
            _ => return,
        };
        // It becomes a part of a path.
        let is_plain = |id: &String| id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let claude_id = event.claude_session_id.clone();
        let Some(claude_id) = claude_id.filter(|id| !event.subagent && is_plain(id)) else {
            return;
        };
        let transcript = self.chats.path(id);
        self.note_usage(Note::Heard {
            pty_id,
            transcript: transcript.map(|path| path.next_to(&claude_id)),
            claude_id,
            what,
            at: now(),
        });
    }

    /// The process is gone, or never came.
    pub(super) fn usage_ended(&self, pty_id: u64) {
        self.note_usage(Note::Ended { pty_id, at: now() });
    }

    /// Before the app ends. Waits a moment at most: what is not stored then
    /// is read when the app starts again.
    pub(super) async fn keep_usage(&self) {
        if !self.usage.is_working() {
            return;
        }
        let (stored, done) = channel();
        self.note_usage(Note::Flush(stored));
        let wait = move || done.recv_timeout(LAST_WAIT);
        let _ = tokio::task::spawn_blocking(wait).await;
    }
}

fn now() -> String {
    utc(Utc::now())
}

/// Lets another thread begin, also when this one fails.
struct Leaving<'a>(&'a Shared);

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            lock(&self.0.notes).taken = false;
        }
    }
}

impl Shared {
    fn work(&self, host: &dyn ClaudeHost) {
        let _leaving = Leaving(self);
        // Terminals whose transcript is looked at once more.
        let mut later: VecDeque<(Instant, u64)> = VecDeque::new();
        loop {
            let note = match self.next(later.front().map(|(at, _)| *at)) {
                Next::Note(note) => note,
                Next::Look => {
                    let due = later.pop_front();
                    let mut runs = lock(&self.runs);
                    if let Some(run) = due.and_then(|(_, pty_id)| runs.get_mut(&pty_id))
                        && let Ok(db) = host.open_db()
                    {
                        run.read(host, &db);
                    }
                    continue;
                }
                Next::Nothing => return,
            };
            if let Note::Flush(done) = note {
                let _ = done.send(());
                continue;
            }
            let look_again = match &note {
                Note::Heard {
                    pty_id,
                    what: What::TurnOver(_),
                    ..
                } => Some(*pty_id),
                _ => None,
            };
            // A host without a database has no dashboard.
            let Ok(db) = host.open_db() else { continue };
            if let Err(e) = take(&mut lock(&self.runs), host, &db, note) {
                // The session may just have been deleted.
                tracing::debug!(target: "claudette::metrics", "the usage of a session is not kept: {e}");
            }
            if let Some(pty_id) = look_again {
                later.retain(|(_, other)| *other != pty_id);
                later.push_back((Instant::now() + LATER, pty_id));
            }
        }
    }

    fn next(&self, due: Option<Instant>) -> Next {
        let wait = due.map_or(STAYS, |due| due.saturating_duration_since(Instant::now()));
        let notes = lock(&self.notes);
        let empty = |notes: &mut Notes| notes.waiting.is_empty();
        let waited = self.changed.wait_timeout_while(notes, wait, empty);
        let (mut notes, _) = waited.unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(note) = notes.waiting.pop_front() {
            return Next::Note(note);
        }
        if due.is_some() {
            return Next::Look;
        }
        notes.taken = false;
        Next::Nothing
    }
}

enum Next {
    Note(Note),
    Look,
    Nothing,
}

fn take(
    runs: &mut HashMap<u64, Run>,
    host: &dyn ClaudeHost,
    db: &Database,
    note: Note,
) -> rusqlite::Result<()> {
    match note {
        Note::AppBegan => {
            for (claude_id, id) in db.open_claude_runs()? {
                let lives = |run: &Run| run.claude_id.as_ref() == Some(&claude_id);
                if !runs.values().any(lives) {
                    after_a_crash(host, db, &claude_id, &id)?;
                }
            }
        }
        Note::Began {
            pty_id,
            id,
            folder,
            runtime,
            at,
        } => {
            let Some(mut run) = Run::new(db, id, at.clone())? else {
                return Ok(());
            };
            (run.folder, run.runtime) = (folder, runtime);
            run.commit = crate::git::commit_of(Path::new(&run.folder));
            let session = db.get_chat_session(&run.id)?;
            // The row of a new fork still has the conversation of its original.
            let claude_id = match db.claude_fork_id(&run.id)? {
                None => session.and_then(|session| session.session_id),
                own => own,
            };
            if let Some(claude_id) = claude_id.filter(|id| !id.is_empty()) {
                run.converse(db, claude_id, &at)?;
            }
            runs.insert(pty_id, run);
        }
        Note::Heard {
            pty_id,
            claude_id,
            transcript,
            what,
            at,
        } => {
            let Some(run) = runs.get_mut(&pty_id) else {
                return Ok(());
            };
            if run.claude_id.as_ref() != Some(&claude_id) {
                run.read(host, db);
                let old = run.claude_id.take();
                run.converse(db, claude_id, &at)?;
                if let Some(old) = old {
                    end(runs, db, &old, &at)?;
                }
            }
            if let Some(run) = runs.get_mut(&pty_id) {
                run.has_hooks = true;
                run.transcript = transcript.or(run.transcript.take());
                run.hears(host, db, what, at)?;
            }
        }
        Note::Ended { pty_id, at } => {
            let Some(mut run) = runs.remove(&pty_id) else {
                return Ok(());
            };
            run.over(host, db, &at)?;
            if let Some(claude_id) = run.claude_id {
                end(runs, db, &claude_id, &at)?;
            }
        }
        Note::Flush(_) => {}
    }
    Ok(())
}

/// The conversation is over, unless another process has it, too.
fn end(runs: &HashMap<u64, Run>, db: &Database, claude_id: &str, at: &str) -> rusqlite::Result<()> {
    let goes_on = |run: &Run| run.claude_id.as_deref() == Some(claude_id);
    if runs.values().any(goes_on) {
        return Ok(());
    }
    db.end_claude_run(claude_id, Some(at))
}

/// The app never saw this process end.
fn after_a_crash(
    host: &dyn ClaudeHost,
    db: &Database,
    claude_id: &str,
    id: &str,
) -> rusqlite::Result<()> {
    if let Some(mut run) = Run::new(db, id.to_string(), now())? {
        run.claude_id = Some(claude_id.to_string());
        run.read(host, db);
    }
    db.end_claude_run(claude_id, None)
}

impl Run {
    /// `None` when there is no such session.
    fn new(db: &Database, id: String, at: String) -> rusqlite::Result<Option<Self>> {
        let owner = db.claude_usage_owner(&id)?;
        Ok(owner.map(|owner| Self {
            id,
            owner,
            claude_id: None,
            transcript: None,
            folder: String::new(),
            commit: None,
            runtime: None,
            has_hooks: false,
            turn: None,
            looked: at,
            places: HashMap::new(),
        }))
    }

    fn converse(&mut self, db: &Database, claude_id: String, at: &str) -> rusqlite::Result<()> {
        self.turn = None;
        self.transcript = None;
        db.begin_claude_run(&claude_id, &self.id, &self.owner, at)?;
        self.claude_id = Some(claude_id);
        Ok(())
    }

    fn hears(
        &mut self,
        host: &dyn ClaudeHost,
        db: &Database,
        what: What,
        at: String,
    ) -> rusqlite::Result<()> {
        let claude_id = self.claude_id.clone().unwrap_or_default();
        match what {
            What::Conversation => Ok(()),
            What::TurnBegan { by_a_person } => {
                // What is sent while Claude works belongs to the same turn.
                let counts = by_a_person && self.turn.is_none();
                self.turn.get_or_insert_with(|| at.clone());
                db.claude_turn_began(&claude_id, &self.id, counts, &at)
            }
            What::TurnOver(outcome) => {
                let noted = db.claude_turn_over(&claude_id, &self.id, outcome, &at);
                self.read(host, db);
                self.look_for_commits(db, &claude_id, at);
                noted
            }
        }
    }

    /// The process is gone.
    fn over(&mut self, host: &dyn ClaudeHost, db: &Database, at: &str) -> rusqlite::Result<()> {
        let messages = self.read(host, db);
        let claude_id = self.claude_id.clone().unwrap_or_default();
        if !self.has_hooks && messages > 0 {
            // Nobody can tell the turns apart, or whether one went wrong.
            db.claude_turn_began(&claude_id, &self.id, true, at)?;
            db.claude_turn_over(&claude_id, &self.id, EndReason::Completed, at)?;
        }
        if self.turn.is_some() || (!self.has_hooks && messages > 0) {
            self.look_for_commits(db, &claude_id, at.to_string());
        }
        Ok(())
    }

    /// Store what the transcripts have now. Returns the number of messages.
    fn read(&mut self, host: &dyn ClaudeHost, db: &Database) -> usize {
        let Some(claude_id) = &self.claude_id else {
            return 0;
        };
        if self.transcript.is_none() {
            self.transcript = Transcript::of_conversation(host, &self.id, claude_id);
        }
        let Some(transcript) = self.transcript.clone() else {
            return 0;
        };
        let mut messages = self.read_one(db, &transcript, None);
        for (of_subagent, length) in transcript.of_subagents() {
            messages += self.read_one(db, &of_subagent, Some(length));
        }
        messages
    }

    fn read_one(&mut self, db: &Database, from: &Transcript, length: Option<u64>) -> usize {
        let path = from.path().to_string_lossy().into_owned();
        let known = self.places.get(&path).cloned();
        let known = known.map_or_else(|| db.claude_usage_place(&path), Ok);
        let Ok(mut place) = known else { return 0 };
        let mut count = 0;
        // Most subagents are done, and their files stay as they are.
        while length != Some(place.offset) {
            let mut slice = match from.usage_after(&place) {
                Ok(Some(slice)) => slice,
                Ok(None) => break,
                Err(e) => {
                    tracing::debug!(target: "claudette::metrics", "a transcript can't be read: {}", e.kind());
                    break;
                }
            };
            slice.messages.retain(|m| m.created_at >= self.owner.since);
            let at = (path.as_str(), &slice.place);
            if db
                .add_claude_usage(&self.id, &self.owner, &slice.messages, at)
                .is_err()
            {
                break;
            }
            count += slice.messages.len();
            place = slice.place;
        }
        self.places.insert(path, place);
        count
    }

    /// Commits in its folder since the turn began.
    fn look_for_commits(&mut self, db: &Database, claude_id: &str, at: String) {
        // Claude also goes on by itself, when work in the background is done.
        let looked = std::mem::replace(&mut self.looked, at);
        let since = self.turn.take().unwrap_or(looked);
        // Most turns make none, and on Windows each `git` is work for the
        // whole computer.
        let commit = crate::git::commit_of(Path::new(&self.folder));
        let is_same = commit.is_some() && commit == self.commit;
        self.commit = commit;
        if is_same || (self.commit.is_none() && crate::git::is_outside(Path::new(&self.folder))) {
            return;
        }
        let Some(runtime) = &self.runtime else { return };
        let found = runtime.block_on(async {
            let look = crate::git::commits_since(&self.folder, &since);
            tokio::time::timeout(GIT_WAIT, look).await
        });
        let found = match found {
            Ok(Ok(found)) => found,
            // Not every repository has a commit.
            Ok(Err(_)) | Err(_) => {
                tracing::debug!(target: "claudette::metrics", "no commits can be read for a session");
                return;
            }
        };
        let commits = found.into_iter().map(|commit| AgentCommit {
            commit_hash: commit.hash,
            workspace_id: Some(self.owner.workspace_id.clone()),
            repository_id: self.owner.repository_id.clone(),
            session_id: Some(claude_id.to_string()),
            additions: commit.additions,
            deletions: commit.deletions,
            files_changed: commit.files_changed,
            committed_at: commit.committed_at,
        });
        if let Err(e) = db.add_claude_commits(claude_id, &self.owner, commits.collect()) {
            tracing::debug!(target: "claudette::metrics", "commits of a session are not kept: {e}");
        }
    }
}

#[cfg(all(test, unix))]
#[path = "usage_tests.rs"]
mod tests;
