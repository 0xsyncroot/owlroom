//! The history of a session: who did and decided what, next to the messages.
//!
//! Entries are written by one thread that lives while there is something to
//! write, so neither Claude nor a person ever waits for it. They are for
//! people only: nothing of them goes to Claude, into logs or into errors.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use super::chat::{Transcript, refusal};
use super::decisions::{Decided, entry};
use super::manager::ClaudeSessions;
use super::team::Team;
use super::{ClaudeHost, Moment, Viewer};
use crate::db::Database;
use crate::model::{ClaudeSessionEvent, ClaudeSessionEventRow};

pub const ACTIVITY_EVENT: &str = "claude-session-activity";

/// Someone who comes back within this time was never away: a tab that is
/// closed and opened again, a connection that broke.
const AWAY: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 120 });
/// The thread goes when nothing came for this long.
const STAYS: Duration = Duration::from_secs(5);
/// As long as a message can be.
const MAX_WORDS: usize = 10_000;
const MAX_TEXT: usize = 200;
const DEFAULT_PAGE: u64 = 100;
const LONGEST_PAGE: u64 = 200;

/// An entry of the history, as clients get it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Activity {
    pub id: String,
    pub chat_session_id: String,
    pub session_name: String,
    pub at_ms: i64,
    /// `None` when nobody can tell.
    pub who: Option<Who>,
    pub kind: String,
    pub text: String,
    pub detail: Option<String>,
    /// Claude's id for the message it belongs to.
    pub prompt_id: Option<String>,
    /// `Viewer::pairing`. Left out for every client: only [`HostActivity`]
    /// has it.
    #[serde(skip)]
    pub pairing: String,
}

impl Activity {
    /// Payload of [`ACTIVITY_EVENT`].
    pub fn event(&self) -> Value {
        json!({ "chat_session_id": self.chat_session_id, "entry": self })
    }

    /// The same for the window of this computer. Whoever passes it on to
    /// other machines calls [`redact_for_remote`] first.
    pub fn host_event(&self) -> Value {
        let entry = HostActivity::from(self.clone());
        json!({ "chat_session_id": self.chat_session_id, "entry": entry })
    }
}

/// Take out of a [`Activity::host_event`] what only this computer may know.
pub fn redact_for_remote(payload: &mut Value) {
    if let Some(entry) = payload.get_mut("entry").and_then(Value::as_object_mut) {
        entry.remove("pairing");
    }
}

/// An entry for the person at this computer, who can tell two people with the
/// same name apart by it.
#[derive(Debug, Serialize)]
pub struct HostActivity {
    #[serde(flatten)]
    pub entry: Activity,
    /// Empty for the person here, for Claude and in older entries.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pairing: String,
}

impl From<Activity> for HostActivity {
    fn from(entry: Activity) -> Self {
        let pairing = entry.pairing.clone();
        Self { entry, pairing }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Who {
    pub name: String,
    pub role: String,
    pub color: Option<u32>,
    pub from_host: bool,
}

#[derive(Debug, Serialize)]
pub struct ActivityPage {
    /// Oldest first.
    pub entries: Vec<Activity>,
    /// Whether there are older ones.
    pub more: bool,
}

/// An [`ActivityPage`] for the person at this computer.
#[derive(Debug, Serialize)]
pub struct HostActivityPage {
    pub entries: Vec<HostActivity>,
    pub more: bool,
}

impl From<ActivityPage> for HostActivityPage {
    fn from(page: ActivityPage) -> Self {
        Self {
            entries: page.entries.into_iter().map(HostActivity::from).collect(),
            more: page.more,
        }
    }
}

enum Note {
    Decided {
        id: String,
        decided: Box<Decided>,
        transcript: Option<Transcript>,
    },
    /// Somebody left: say so when they stay away.
    Look,
    /// Everything before it is written.
    Flush(std::sync::mpsc::Sender<()>),
}

/// The same after a new connection: a session, a name and a role.
type Person = (String, String, String);

#[derive(Default)]
struct Notes {
    waiting: VecDeque<Note>,
    /// A thread takes them.
    taken: bool,
}

/// Who is in which session, and who left it a moment ago. The person at this
/// computer is not worth a note.
#[derive(Default)]
struct People {
    here: HashMap<String, Vec<Viewer>>,
    away: HashMap<Person, (Viewer, Moment)>,
}

struct Shared {
    team: Arc<Team>,
    notes: Mutex<Notes>,
    changed: Condvar,
    people: Mutex<People>,
}

pub(super) struct Recorder(Arc<Shared>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Recorder {
    pub(super) fn new(team: Arc<Team>) -> Self {
        Self(Arc::new(Shared {
            team,
            notes: Mutex::default(),
            changed: Condvar::new(),
            people: Mutex::default(),
        }))
    }

    fn add(&self, host: Arc<dyn ClaudeHost>, note: Note) {
        let mut notes = lock(&self.0.notes);
        notes.waiting.push_back(note);
        if !notes.taken {
            let shared = self.0.clone();
            let started = std::thread::Builder::new()
                .name("claude-activity".into())
                .spawn(move || shared.write_all(&*host));
            // Without one the next note tries again.
            notes.taken = started.is_ok();
        }
        drop(notes);
        self.0.changed.notify_one();
    }

    /// Write everything that is known, also who left a moment ago.
    fn flush(&self, host: Arc<dyn ClaudeHost>) -> std::sync::mpsc::Receiver<()> {
        let (done, wait) = std::sync::mpsc::channel();
        self.add(host, Note::Flush(done));
        wait
    }

    fn is_used(&self) -> bool {
        let people = lock(&self.0.people);
        lock(&self.0.notes).taken || !people.away.is_empty()
    }
}

impl Shared {
    fn write_all(&self, host: &dyn ClaudeHost) {
        while let Some(notes) = self.next() {
            let mut entries = Vec::new();
            let mut done = Vec::new();
            {
                let mut people = lock(&self.people);
                for note in notes {
                    match note {
                        Note::Decided {
                            id,
                            decided,
                            transcript,
                        } => entries.push((id, with_words(*decided, transcript))),
                        Note::Look => {}
                        Note::Flush(waits) => {
                            entries.extend(people.left(Duration::ZERO));
                            done.push(waits);
                        }
                    }
                }
                entries.extend(people.left(AWAY));
            }
            if !entries.is_empty() {
                write(host, &self.team, entries);
            }
            for waits in done {
                let _ = waits.send(());
            }
        }
    }

    /// What came meanwhile, or nothing when somebody may have left for good.
    /// `None` when there was nothing to do for a while.
    fn next(&self) -> Option<VecDeque<Note>> {
        let is_away = !lock(&self.people).away.is_empty();
        let wait = if is_away { AWAY.min(STAYS) } else { STAYS };
        let empty = |notes: &mut Notes| notes.waiting.is_empty();
        let notes = lock(&self.notes);
        let waited = self.changed.wait_timeout_while(notes, wait, empty);
        let (mut notes, _) = waited.unwrap_or_else(PoisonError::into_inner);
        if notes.waiting.is_empty() && !is_away {
            notes.taken = false;
            return None;
        }
        Some(std::mem::take(&mut notes.waiting))
    }
}

fn person(id: &str, viewer: &Viewer) -> Person {
    (id.to_string(), viewer.name.clone(), viewer.role.clone())
}

impl People {
    /// These are in the session now. Returns who is new, and whether somebody
    /// left. One person may be there twice.
    fn are(&mut self, id: &str, now: Vec<Viewer>, at: Moment) -> (Vec<Viewer>, bool) {
        let before = match now.is_empty() {
            true => self.here.remove(id),
            false => self.here.insert(id.to_string(), now.clone()),
        };
        let before = before.unwrap_or_default();
        let is_in = |list: &[Viewer], one: &Viewer| {
            let same = |other: &Viewer| (&other.name, &other.role) == (&one.name, &one.role);
            list.iter().any(same)
        };
        let mut came: Vec<Viewer> = Vec::new();
        for viewer in now.iter().filter(|viewer| !is_in(&before, viewer)) {
            let was_away = self.away.remove(&person(id, viewer)).is_some();
            if !was_away && !is_in(&came, viewer) {
                came.push(viewer.clone());
            }
        }
        let mut left = false;
        for viewer in before.into_iter().filter(|viewer| !is_in(&now, viewer)) {
            self.away.insert(person(id, &viewer), (viewer, at));
            left = true;
        }
        (came, left)
    }

    /// Those who have been away for `long`.
    fn left(&mut self, long: Duration) -> Vec<(String, ClaudeSessionEvent)> {
        let is_gone = |_: &Person, away: &mut (Viewer, Moment)| away.1.at.elapsed() >= long;
        let gone = self.away.extract_if(is_gone);
        gone.map(|(person, (viewer, at))| (person.0, entry("left", "", Some(&viewer), at)))
            .collect()
    }
}

pub(super) fn by_claude(event: ClaudeSessionEvent) -> ClaudeSessionEvent {
    ClaudeSessionEvent {
        who_name: Some("Claude".to_string()),
        ..event
    }
}

fn with_words(decided: Decided, transcript: Option<Transcript>) -> ClaudeSessionEvent {
    let mut event = decided.event;
    if decided.comment_in_transcript
        && let (Some(transcript), Some(prompt)) = (transcript, &event.prompt_id)
    {
        event.detail = refusal::words(&transcript, prompt);
    }
    event
}

fn cut(text: &str, max: usize) -> String {
    let text = super::history::clean_text(text);
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    text.chars().take(max - 1).chain(['…']).collect()
}

fn write(host: &dyn ClaudeHost, team: &Team, entries: Vec<(String, ClaudeSessionEvent)>) {
    let db = match host.open_db() {
        Ok(db) => db,
        Err(e) => {
            tracing::warn!(target: "owlroom::pty", "the activity is not kept: {e}");
            return;
        }
    };
    for (chat_session_id, mut event) in entries {
        let max = if event.kind == "answer" {
            MAX_WORDS
        } else {
            MAX_TEXT
        };
        event.text = cut(&event.text, max);
        event.detail = event.detail.map(|detail| cut(&detail, MAX_WORDS));
        event.detail = event.detail.filter(|detail| !detail.is_empty());
        match db.add_claude_session_event(&chat_session_id, &event) {
            Ok(id) => {
                let row = ClaudeSessionEventRow {
                    id,
                    chat_session_id,
                    event,
                };
                tell(host, team, &db, row);
            }
            // The session may just have been deleted.
            Err(_) => {
                tracing::debug!(target: "owlroom::pty", %chat_session_id, "an entry of the activity was not kept");
            }
        }
    }
}

/// Tell those who may read it about an entry that was just stored.
pub(super) fn tell(host: &dyn ClaudeHost, team: &Team, db: &Database, row: ClaudeSessionEventRow) {
    let session = db.get_chat_session(&row.chat_session_id);
    let name = session.ok().flatten().map(|session| session.name);
    host.activity(&shown(team, row, name.unwrap_or_default()));
}

fn shown(team: &Team, row: ClaudeSessionEventRow, session_name: String) -> Activity {
    let event = row.event;
    let who = event.who_name.map(|name| Who {
        color: team.color_of(&name, event.from_host),
        name,
        role: event.who_role.unwrap_or_default(),
        from_host: event.from_host,
    });
    Activity {
        id: row.id,
        chat_session_id: row.chat_session_id,
        session_name,
        at_ms: event.at_ms,
        who,
        kind: event.kind,
        text: event.text,
        detail: event.detail,
        prompt_id: event.prompt_id,
        pairing: event.pairing,
    }
}

impl ClaudeSessions {
    /// Keep what was decided and tell those who may read it.
    pub(super) fn decided(&self, id: &str, decided: Vec<Decided>) {
        if decided.is_empty() {
            return;
        }
        let Some(host) = self.host() else { return };
        for mut decided in decided {
            // The question that was answered, in Claude's words.
            if decided.event.kind == "answer" {
                let question = decided.event.detail.take();
                decided.event.detail = question.map(|text| self.tags_for_people(text));
            }
            let needs_words = decided.comment_in_transcript;
            let transcript = needs_words.then(|| self.chats.path(id)).flatten();
            let note = Note::Decided {
                id: id.to_string(),
                decided: Box::new(decided),
                transcript,
            };
            self.activity.add(host.clone(), note);
        }
    }

    /// `kind` was done by `who` just now.
    pub(super) fn did(&self, id: &str, kind: &str, text: &str, who: Option<&Viewer>) {
        self.decided(id, vec![entry(kind, text, who, Moment::now()).into()]);
    }

    /// `kind` was done by Claude just now.
    pub(super) fn did_by_claude(&self, id: &str, kind: &str, text: &str) {
        let event = by_claude(entry(kind, text, None, Moment::now()));
        self.decided(id, vec![event.into()]);
    }

    /// These people are in the session now.
    pub(super) fn present(&self, id: &str, viewers: &[Viewer]) {
        let remote = viewers.iter().filter(|viewer| !viewer.is_local());
        let remote: Vec<Viewer> = remote.cloned().collect();
        let mut people = lock(&self.activity.0.people);
        if remote.is_empty() && !people.here.contains_key(id) {
            return;
        }
        let at = Moment::now();
        let (came, left) = people.are(id, remote, at);
        drop(people);
        let joined = |viewer: &Viewer| entry("joined", "", Some(viewer), at).into();
        self.decided(id, came.iter().map(joined).collect());
        if let Some(host) = self.host().filter(|_| left) {
            self.activity.add(host, Note::Look);
        }
    }

    /// Before the app ends. Waits a moment at most.
    pub(super) async fn keep_activity(&self) {
        let Some(host) = self.host().filter(|_| self.activity.is_used()) else {
            return;
        };
        let written = self.activity.flush(host);
        let wait = move || written.recv_timeout(Duration::from_secs(2));
        let _ = tokio::task::spawn_blocking(wait).await;
    }

    /// The newest page before the entry `before`, with the messages. `may_see`
    /// decides about the sessions that `id` opened.
    pub async fn list_activity(
        self: &Arc<Self>,
        id: &str,
        with_children: bool,
        before: Option<&str>,
        limit: Option<u64>,
        remote: bool,
    ) -> Result<ActivityPage, String> {
        let host = self.host().ok_or("Claude sessions are not ready yet")?;
        let limit = limit.unwrap_or(DEFAULT_PAGE).clamp(1, LONGEST_PAGE) as usize;
        let (sessions, id) = (self.clone(), id.to_string());
        let before = before.map(str::to_string);
        let read = move || {
            let db = host.open_db()?;
            let failed = |_| "The activity can't be read".to_string();
            let mut ids = vec![id.clone()];
            if with_children {
                ids.extend(db.sessions_opened_by(&id).map_err(failed)?);
            }
            // The first one was checked by the caller.
            ids.retain(|child| *child == id || !remote || sessions.is_shared(child));
            let mut names = HashMap::new();
            for id in &ids {
                let session = db.get_chat_session(id).map_err(failed)?;
                names.insert(id.clone(), session.map_or(String::new(), |s| s.name));
            }
            // One more tells whether that is all.
            let rows = db.list_claude_session_events(&ids, before.as_deref(), limit as u32 + 1);
            let mut rows = rows.map_err(failed)?;
            let more = rows.len() > limit;
            if more {
                rows.remove(0);
            }
            // Sharing may have ended while they were read.
            rows.retain(|row| {
                row.chat_session_id == id || !remote || sessions.is_shared(&row.chat_session_id)
            });
            let entries = rows.into_iter().map(|row| {
                let name = names.get(&row.chat_session_id).cloned();
                shown(&sessions.team, row, name.unwrap_or_default())
            });
            Ok(ActivityPage {
                entries: entries.collect(),
                more,
            })
        };
        let read = tokio::task::spawn_blocking(read).await;
        // What it says may have words of the entries in it.
        read.map_err(|_| "The activity can't be read".to_string())?
    }
}
