//! Follows Codex or Antigravity while it runs: writes what is said into the
//! conversation file of the session, and tells the rest of the app what
//! Claude's hooks would tell.
//!
//! What they write themselves is the truth. Their hooks add what is not in
//! there: which conversation it is, and for Antigravity when a turn is over.
//! Where the hooks don't reach us, the files and the screen have to do.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime};

use tokio::sync::{Notify, watch};

use super::super::hook::HookEvent;
use super::super::input_box::InputBox;
use super::super::manager::{ClaudeSessions, HookNotes, lock};
use super::super::{ClaudeHost, NativeCommand, gist, history};
use super::native::Native;
use super::record::Record;
use super::screen::says_working;
use super::talk::{self, Line, Said, Talk};
use super::{OtherRun, SessionAgent, antigravity, codex, launch};
use crate::agent_mcp::protocol::BridgeResponse;

const POLL: Duration = Duration::from_millis(500);
/// Antigravity's hook may come just before its last line is there.
const LAST_LINE_WAIT: Duration = Duration::from_millis(300);
/// So many looks in a row without a sign of work: nothing said that the turn
/// is over, as when a person stops it.
const STILL_LOOKS: u8 = 5;
/// Looking for the file of a conversation that no hook has named.
const FIND_EVERY: u8 = 4;
const DONE_WAIT: Duration = Duration::from_secs(5);
/// More messages than would ever wait.
const MAX_NOTES: usize = 64;

pub(in super::super) struct Scribe {
    session: String,
    run: OtherRun,
    record: Record,
    began: SystemTime,
    codex_home: Option<PathBuf>,
    state: Mutex<State>,
    /// Messages that it has and did not write down yet, each with what it was
    /// told about who sent it.
    by_whom: Mutex<VecDeque<(String, String)>>,
    /// It got what it had to know.
    told: AtomicBool,
    wake: Notify,
    over: AtomicBool,
    done: watch::Sender<bool>,
}

struct State {
    native: Option<Native>,
    conversation: Option<String>,
    talk: Option<Talk>,
    /// How much was read of the conversations that it left for another one.
    left: HashMap<String, u64>,
    in_turn: bool,
    /// Counts the prompts.
    turn: u32,
    /// The last words of the turn, if nothing came after them.
    last_words: Option<String>,
    still: u8,
    finds: u8,
}

impl Scribe {
    /// `known`: see [`read_before`].
    pub(in super::super) fn new(
        session: &str,
        command: &NativeCommand,
        known: u64,
    ) -> Option<Arc<Self>> {
        let run = OtherRun::clone(command.other.as_ref()?);
        let (conversation, native) = match run.own.clone() {
            Some((id, path)) => (Some(id), Native::of(run.agent, path, known)),
            None => (None, None),
        };
        Some(Arc::new(Self {
            codex_home: codex::home(&command.env),
            session: session.to_string(),
            record: Record::at(run.record.clone(), run.record_id.clone()),
            run,
            began: SystemTime::now(),
            state: Mutex::new(State {
                native,
                conversation,
                talk: None,
                left: HashMap::new(),
                in_turn: false,
                turn: 0,
                last_words: None,
                still: 0,
                finds: 0,
            }),
            by_whom: Mutex::default(),
            told: AtomicBool::new(false),
            wake: Notify::new(),
            over: AtomicBool::new(false),
            done: watch::Sender::new(false),
        }))
    }

    /// The process is gone. All it said is still to be read.
    pub(in super::super) fn end(&self) {
        self.over.store(true, SeqCst);
        self.wake.notify_one();
    }

    /// Returns once nothing more is written into the conversation file.
    pub(in super::super) async fn done(&self) {
        let mut done = self.done.subscribe();
        let _ = tokio::time::timeout(DONE_WAIT, done.wait_for(|done| *done)).await;
    }

    /// Runs as long as the process, and until all is written.
    pub(in super::super) async fn follow(self: Arc<Self>, notes: Arc<HookNotes>) {
        let mut start = self.event("SessionStart");
        start.model = None;
        notes.note(start).await;
        loop {
            let is_over = self.over.load(SeqCst);
            let (scribe, sessions) = (self.clone(), notes.sessions().clone());
            let read = move || scribe.write_on(&sessions, is_over);
            let events = tokio::task::spawn_blocking(read).await.unwrap_or_default();
            notes.note_all(events).await;
            if is_over {
                break;
            }
            let _ = tokio::time::timeout(POLL, self.wake.notified()).await;
        }
        self.done.send_replace(true);
    }

    /// One of its hooks called.
    pub(in super::super) async fn hook(
        self: &Arc<Self>,
        event: HookEvent,
        notes: &Arc<HookNotes>,
    ) -> BridgeResponse {
        if event.subagent {
            return BridgeResponse::ok("noted");
        }
        match event.event.as_str() {
            "SessionStart" | "PreInvocation" => {
                let (scribe, sessions) = (self.clone(), notes.sessions().clone());
                let name = event.event.clone();
                let found = move || {
                    let named = event.claude_session_id.zip(event.transcript_path);
                    let (id, path) = named?;
                    Some(scribe.talks_in(&sessions, id, path.into()))
                };
                let events = tokio::task::spawn_blocking(found).await;
                let events = events.unwrap_or_default().unwrap_or_default();
                notes.note_all(events).await;
                self.wake.notify_one();
                let text = self.run.handover.as_deref();
                let text = text.filter(|_| !self.told.swap(true, SeqCst));
                let told = text.and_then(|text| launch::context_for(self.run.agent, &name, text));
                return BridgeResponse {
                    data: told,
                    ..BridgeResponse::ok("noted")
                };
            }
            // Only Codex calls it, before it writes the message down.
            "UserPromptSubmit" => {
                let prompt = event.prompt.unwrap_or_default();
                let note = notes.who_sent(&prompt).filter(|_| !prompt.is_empty());
                let told = note
                    .as_deref()
                    .and_then(|text| launch::context_for(self.run.agent, &event.event, text));
                if let Some(note) = note {
                    let mut by_whom = lock(&self.by_whom);
                    if by_whom.len() == MAX_NOTES {
                        by_whom.pop_front();
                    }
                    by_whom.push_back((prompt, note));
                }
                return BridgeResponse {
                    data: told,
                    ..BridgeResponse::ok("noted")
                };
            }
            "Stop" | "StopFailure" | "Interrupt" => {
                let said = match (event.event.as_str(), &event.error) {
                    ("Interrupt", _) => Said::Stopped,
                    (_, Some(why)) => antigravity::failed(why),
                    _ => Said::Over { duration_ms: None },
                };
                let (scribe, notes) = (self.clone(), notes.clone());
                tokio::spawn(async move {
                    let sessions = notes.sessions().clone();
                    let (now, then) = (scribe.clone(), sessions.clone());
                    // It may go on with the next message at once.
                    let turn = tokio::task::spawn_blocking(move || now.turn_now(&then)).await;
                    let (events, turn) = turn.unwrap_or_default();
                    notes.note_all(events).await;
                    tokio::time::sleep(LAST_LINE_WAIT).await;
                    let end = move || scribe.turn_is_over(&sessions, turn, said);
                    let events = tokio::task::spawn_blocking(end).await.unwrap_or_default();
                    notes.note_all(events).await;
                });
            }
            _ => {}
        }
        BridgeResponse::ok("noted")
    }

    /// Its conversation is `id` now, in the file `path`. Returns what it still
    /// said in the one before. May block.
    fn talks_in(
        &self,
        sessions: &Weak<ClaudeSessions>,
        id: String,
        path: PathBuf,
    ) -> Vec<HookEvent> {
        let mut state = lock(&self.state);
        if state.conversation.as_deref() == Some(&*id) {
            return Vec::new();
        }
        let events = self.read(&mut state);
        let known = state.left.get(&id).copied().unwrap_or(0);
        let next = Native::of(self.run.agent, path, known);
        let last = std::mem::replace(&mut state.native, next);
        let last = state.conversation.replace(id).zip(last);
        state
            .left
            .extend(last.map(|(id, native)| (id, native.read_to)));
        self.save(sessions, &state);
        events
    }

    fn event(&self, name: &str) -> HookEvent {
        HookEvent {
            event: name.to_string(),
            claude_session_id: Some(self.record.id.clone()),
            transcript_path: Some(self.record.path.to_string_lossy().into_owned()),
            ..HookEvent::default()
        }
    }

    /// May block.
    fn write_on(&self, sessions: &Weak<ClaudeSessions>, is_over: bool) -> Vec<HookEvent> {
        let mut state = lock(&self.state);
        if state.native.is_none() {
            state.finds = (state.finds + 1) % FIND_EVERY;
            if (state.finds == 0 || is_over)
                && let Some((id, path)) = self.found()
            {
                state.native = Native::of(self.run.agent, path, 0);
                state.conversation = Some(id);
            }
        }
        let before = state.native.as_ref().map(|native| native.read_to);
        let mut events = self.read(&mut state);
        if state.in_turn && (is_over || self.stands_still(sessions, &mut state)) {
            let said = match state.last_words {
                Some(_) if !is_over => Said::Over { duration_ms: None },
                _ => Said::Stopped,
            };
            events.extend(self.write(&mut state, vec![now(said)]));
        }
        if is_over && let Some(talk) = &mut state.talk {
            let rows = talk.close(&talk::now());
            if let Err(e) = self.record.add(&rows) {
                self.warn("could not write the end", &e);
            }
        }
        if state.native.as_ref().map(|native| native.read_to) != before {
            self.save(sessions, &state);
        }
        events
    }

    /// The conversation that the agent began here, when no hook has named it.
    /// The person may use it in the same folder outside of this session: ours
    /// was told where the handover is, and that path has the id of the record.
    fn found(&self) -> Option<(String, PathBuf)> {
        let ours = &self.record.id;
        let mut found = match self.run.agent {
            SessionAgent::Claude => return None,
            SessionAgent::Codex => {
                codex::begun_since(self.codex_home.as_deref()?, self.began, ours)
            }
            SessionAgent::Antigravity => {
                antigravity::begun_since(&antigravity::home()?, self.began, ours)
            }
        };
        found.pop().filter(|_| found.is_empty())
    }

    /// What it said until now, and in which turn it is. May block.
    fn turn_now(&self, sessions: &Weak<ClaudeSessions>) -> (Vec<HookEvent>, u32) {
        let mut state = lock(&self.state);
        let events = self.read(&mut state);
        self.save(sessions, &state);
        (events, state.turn)
    }

    /// May block.
    fn turn_is_over(
        &self,
        sessions: &Weak<ClaudeSessions>,
        turn: u32,
        said: Said,
    ) -> Vec<HookEvent> {
        let mut state = lock(&self.state);
        let mut events = self.read(&mut state);
        if state.in_turn && state.turn == turn {
            events.extend(self.write(&mut state, vec![now(said)]));
        }
        self.save(sessions, &state);
        events
    }

    /// Antigravity shows that it does nothing, and has for a while.
    fn stands_still(&self, sessions: &Weak<ClaudeSessions>, state: &mut State) -> bool {
        if self.run.agent != SessionAgent::Antigravity {
            return false;
        }
        let rows = sessions
            .upgrade()
            .and_then(|sessions| sessions.hub.screen(&self.session));
        let still = rows.is_some_and(|rows| InputBox::is_in(&rows) && !says_working(&rows));
        state.still = if still { state.still + 1 } else { 0 };
        state.still >= STILL_LOOKS
    }

    fn read(&self, state: &mut State) -> Vec<HookEvent> {
        let Some(native) = &mut state.native else {
            return Vec::new();
        };
        let before = (native.clone(), state.talk.clone());
        let said = native.read_on();
        let written = said.and_then(|said| {
            self.add(state, &said)?;
            Ok(said)
        });
        match written {
            Ok(said) => self.tell(state, &said),
            Err(e) => {
                self.warn("could not read or write on", &e);
                // The next look reads and writes it again.
                (state.native, state.talk) = (Some(before.0), before.1);
                Vec::new()
            }
        }
    }

    fn write(&self, state: &mut State, said: Vec<Line>) -> Vec<HookEvent> {
        if let Err(e) = self.add(state, &said) {
            self.warn("could not write on", &e);
        }
        self.tell(state, &said)
    }

    fn add(&self, state: &mut State, said: &[Line]) -> std::io::Result<()> {
        if said.is_empty() {
            return Ok(());
        }
        let talk = match &mut state.talk {
            Some(talk) => talk,
            none => none.insert(self.record.hand_to(self.run.agent, &self.run.folder)?),
        };
        let model = state.native.as_ref().and_then(Native::model);
        talk.model = model.map(str::to_string).or(talk.model.take());
        let mut rows = Vec::new();
        let mut noted = Vec::new();
        for line in said {
            rows.extend(talk.take(line.clone()));
            if let Said::Prompt(text) = &line.said
                && let Some(one) = self.note_about(text, &noted)
            {
                let (said, at) = (Said::Note(one.1.clone()), line.at.clone());
                rows.extend(talk.take(Line { said, at }));
                noted.push(one);
            }
        }
        self.record.add(&rows)?;
        // Not before: what could not be written is read once more.
        lock(&self.by_whom).retain(|one| !noted.contains(one));
        Ok(())
    }

    /// What the agent was told about `prompt`, unless it is one of `noted`.
    fn note_about(&self, prompt: &str, noted: &[(String, String)]) -> Option<(String, String)> {
        let prompt = history::clean_prompt(prompt);
        let by_whom = lock(&self.by_whom);
        let mut all = by_whom.iter().filter(|one| !noted.contains(one));
        all.find(|(text, _)| *text == prompt).cloned()
    }

    fn tell(&self, state: &mut State, said: &[Line]) -> Vec<HookEvent> {
        let heard = said.iter().filter_map(|line| self.heard(state, &line.said));
        let mut events: Vec<HookEvent> = heard.collect();
        let model = state.native.as_ref().and_then(Native::model);
        for event in &mut events {
            event.model = model.map(str::to_string);
        }
        events
    }

    fn warn(&self, what: &str, e: &std::io::Error) {
        tracing::warn!(target: "owlroom::chat", session = self.session, "{what}: {e}");
    }

    /// What Claude's hooks would have said.
    fn heard(&self, state: &mut State, said: &Said) -> Option<HookEvent> {
        state.still = 0;
        let last_words = state.last_words.take();
        let over = |state: &mut State| std::mem::replace(&mut state.in_turn, false);
        match said {
            Said::Prompt(text) => {
                state.in_turn = true;
                state.turn += 1;
                let prompt = history::clean_prompt(text);
                Some(HookEvent {
                    prompt: Some(prompt).filter(|text| history::is_from_a_person(text)),
                    ..self.event("UserPromptSubmit")
                })
            }
            Said::Text(text) => {
                state.last_words = Some(text.clone());
                None
            }
            Said::Over { .. } => over(state).then(|| HookEvent {
                gist: last_words.as_deref().and_then(gist::of),
                said: last_words,
                ..self.event("Stop")
            }),
            Said::Stopped => over(state).then(|| self.event("Interrupt")),
            Said::Failed { .. } => {
                state.in_turn = false;
                Some(self.event("StopFailure"))
            }
            Said::Call { .. } | Said::Answer { .. } | Said::Note(_) => None,
        }
    }

    /// Where to read on after the app was closed.
    fn save(&self, sessions: &Weak<ClaudeSessions>, state: &State) {
        let host = sessions.upgrade().and_then(|sessions| sessions.host());
        let known = state.conversation.as_deref().zip(state.native.as_ref());
        let (Some(host), Some((conversation, native))) = (host, known) else {
            return;
        };
        let path = native.path.to_string_lossy();
        let place = (Some(&*path), native.read_to);
        let agent = self.run.agent.id();
        let saved = host.open_db().and_then(|db| {
            db.save_agent_conversation(&self.session, agent, conversation, place)
                .map_err(|e| e.to_string())?;
            let Some((model, effort)) = native.choice() else {
                return Ok(());
            };
            db.agent_uses_model(&self.session, agent, model, effort)
                .map_err(|e| e.to_string())
        });
        if let Err(e) = saved {
            tracing::warn!(target: "owlroom::chat", session = self.session, "could not note the place: {e}");
        }
    }
}

fn now(said: Said) -> Line {
    Line {
        said,
        at: talk::now(),
    }
}

/// How far the agent's own file was read in earlier runs. May block.
pub(in super::super) fn read_before(host: &dyn ClaudeHost, session: &str, run: &OtherRun) -> u64 {
    let known = host.open_db().and_then(|db| {
        let known = db.session_agents(session);
        known.map_err(|e| e.to_string())
    });
    let mut known = known.unwrap_or_default().into_iter();
    let row = known.find(|row| row.agent == run.agent.id());
    row.map_or(0, |row| row.read_to)
}
