//! Who watches which session, what they have seen, and what it is doing.
//!
//! Pure bookkeeping behind one lock: no IO, no waiting. Every call that
//! depends on time takes it as an argument. The lock covers "register a
//! viewer" and "queue its snapshot" together, so live output that follows
//! continues exactly where the snapshot ends.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::agents::{SessionAgent, screen};
use super::decisions::Decisions;
use super::grid::{Grid, Screen};
use super::hook::{HookEvent, clean_detail};
use super::input::InputTracker;
use super::input_box::InputBox;
use super::mode;
use super::question;
use super::reader::{ECHO_WINDOW, FLUSH_INTERVAL, STREAM_INTERVAL};
use super::retry::Retry;
use super::screen::{Modes, Piece, Scanner, title_of, title_says_working};
use super::scrollback::{SCROLLBACK_BYTES, Scrollback};
use super::senders::{Keyboard, Senders};
use super::sharing::{Changed, Sharing};
use super::side_question::{LeftOpen, Side};
use super::step::ClaudeStep;
use super::team::Place;
use super::{
    ActivityState, Asked, InBackground, LOCAL_VIEWER, LastPrompt, LastSend, LiveSession, Moment,
    NOT_FOUND, OutSink, PermissionMode, PtyOut, STOPPED, StillRuns, Viewer, WaitReason, Waiting,
};

/// How long Claude may take to go on after an answer.
const ANSWER_TAKEN: Duration = Duration::from_millis(1500);
/// How often to read the screen of another agent while it draws.
const LOOK_EVERY: Duration = Duration::from_millis(600);

/// Output this recent means the session is working, when its title does not
/// say.
const RUNNING_WINDOW: Duration = Duration::from_millis(1500);
/// Output this soon after a resize is the redraw it caused.
const REDRAW_WINDOW: Duration = Duration::from_millis(1000);
/// Batches of output that nobody sees.
const UNSEEN_INTERVAL: Duration = Duration::from_millis(50);
const TYPING_WINDOW: Duration = Duration::from_secs(3);
/// How often to look at viewers that fell behind.
const BEHIND_TICK: Duration = Duration::from_millis(50);
const ACTIVITY_TICK: Duration = Duration::from_millis(250);
const BRACKETED_PASTE: u16 = 2004;
/// A screen is read once it stood still this long, or it may be half drawn.
const DRAWN: Duration = Duration::from_millis(100);
const MAX_LAST_LINES: usize = 6;
/// How long after its start Claude may not have drawn its input box yet.
const BOX_WAIT: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 15 });
/// A session that nobody watches is packed after this long without output.
const PACK_AFTER: Duration = Duration::from_secs(3);
/// Everybody waits meanwhile, so not all at once.
const PACKED_PER_TICK: usize = 16;
/// No hook by now means that the person's settings turn hooks off.
const HOOKS_OVERDUE: Duration = Duration::from_secs(10);

/// A viewer about to join.
pub struct Joining {
    pub viewer: Viewer,
    /// Columns and rows of the viewer's terminal. `None` for one who has the
    /// session open without its terminal: everything but output and size.
    pub size: Option<(u16, u16)>,
    pub out: OutSink,
}

struct Slot {
    joined: Joining,
    /// Its queue was full: it gets a fresh snapshot once there is room.
    behind: bool,
    input: InputTracker,
    typing_until: Option<Instant>,
}

struct Session {
    agent: SessionAgent,
    workspace_id: String,
    pty_id: u64,
    cols: u16,
    rows: u16,
    slots: Vec<Slot>,
    scrollback: Scrollback,
    grid: Grid,
    /// The latest output, unless it has been packed since.
    loose_since: Option<Instant>,
    offset: u64,
    scanner: Scanner,
    modes: Modes,
    running: bool,
    /// Whether the title says it is working. `None` until a title did, since
    /// titles can be turned off.
    spinning: Option<bool>,
    last_output: Option<Instant>,
    quiet_until: Option<Instant>,
    /// Someone sent something: before that Claude has nothing to work on.
    asked: bool,
    /// A turn has begun and is not over. Only for agents other than Claude:
    /// the titles of their terminals are not to be relied on.
    in_turn: bool,
    last_send: Option<LastSend>,
    waiting: Option<Waiting>,
    start: Start,
    /// When to look whether Claude still asks something, see [`Hub::answered`].
    look_again: Option<Instant>,
    /// Claude's hooks reach us, so `waiting` can be relied on.
    hooked: bool,
    expects_hooks: bool,
    signs_in: bool,
    on_saved_key: bool,
    since_ms: u64,
    started: Moment,
    permission_mode: PermissionMode,
    senders: Senders,
    decisions: Decisions,
    last_prompt: Option<LastPrompt>,
    first_prompt: Option<LastPrompt>,
    waiting_for: Vec<Asked>,
    step: Option<ClaudeStep>,
    retry: Option<Retry>,
    still_runs: Vec<StillRuns>,
    /// How Claude's last answer began.
    gist: Option<String>,
    /// Someone, or the app itself (`None`), told the process to end.
    stopped: Option<Option<Viewer>>,
    /// Its process ends, and the session stays.
    goes_to_rest: bool,
    side: Side,
}

/// What Claude asks before it takes prompts, such as whether to trust the
/// folder. No hook tells, so it is read from the screen.
#[derive(Default)]
struct Start {
    asks: Option<Waiting>,
    /// When it drew something that nobody has looked at.
    drew: Option<Instant>,
    /// It takes prompts. Lists that come later were opened by a person.
    over: bool,
    had_box: bool,
}

#[derive(Default)]
struct State {
    sessions: HashMap<String, Session>,
    /// Those without a process that start again when somebody needs them.
    resting: HashMap<String, LiveSession>,
    sharing: Sharing,
    /// Who was mentioned in a session and has not looked since, see
    /// [`Viewer::person`].
    tagged: HashMap<String, Vec<String>>,
}

pub struct Hub {
    state: Mutex<State>,
}

/// A process that just started.
pub struct Started {
    pub workspace_id: String,
    pub pty_id: u64,
    /// Columns and rows.
    pub size: (u16, u16),
    /// The prompt it started with, and whose it is.
    pub asked: Option<(String, Viewer)>,
    /// It has our hooks, so its first note is to be expected.
    pub expects_hooks: bool,
    /// See [`super::NativeCommand::signs_in`].
    pub signs_in: bool,
    /// It signs in with the API key that Owlroom keeps.
    pub on_saved_key: bool,
    pub permission_mode: PermissionMode,
    pub last_prompt: Option<LastPrompt>,
    pub first_prompt: Option<LastPrompt>,
    pub agent: SessionAgent,
}

/// A prompt Claude received.
pub struct Prompt {
    pub sent_at_ms: u64,
    /// `None` when nobody can tell.
    pub sender: Option<Viewer>,
    pub text: String,
    /// Claude's id for it.
    pub prompt_id: Option<String>,
}

impl Prompt {
    fn new(text: String, sent: Option<(Viewer, Moment)>, now: Moment) -> Self {
        Self {
            sent_at_ms: sent.as_ref().map_or(now.ms, |(_, at)| at.ms),
            sender: sent.map(|(viewer, _)| viewer),
            text,
            prompt_id: None,
        }
    }
}

/// Why a viewer could not join.
#[derive(Debug, PartialEq, Eq)]
pub enum JoinError {
    /// Private, and the viewer is on another machine.
    NotShared,
    /// The session has no process.
    NotRunning,
}

/// What is left to tell the viewers of a session that ended.
pub struct Ended {
    pub session: LiveSession,
    /// Viewers whose queue was full: send these with waiting.
    pub undelivered: Vec<(OutSink, Vec<PtyOut>)>,
}

impl Slot {
    fn new(joined: Joining) -> Self {
        Self {
            joined,
            behind: false,
            input: InputTracker::default(),
            typing_until: None,
        }
    }

    fn id(&self) -> &str {
        &self.joined.viewer.id
    }

    fn shows_terminal(&self) -> bool {
        self.joined.size.is_some()
    }

    fn has_room(&self) -> bool {
        let out = &self.joined.out;
        out.capacity() * 2 >= out.max_capacity()
    }
}

impl Session {
    /// Without what [`State::live`] knows.
    fn live(&self, id: &str, shared: bool) -> LiveSession {
        LiveSession {
            chat_session_id: id.to_string(),
            workspace_id: self.workspace_id.clone(),
            pty_id: self.pty_id,
            state: if self.running {
                ActivityState::Running
            } else {
                ActivityState::Idle
            },
            shared,
            cols: self.cols,
            rows: self.rows,
            viewers: self.slots.iter().map(|s| s.joined.viewer.clone()).collect(),
            typing: self
                .slots
                .iter()
                .filter(|s| s.typing_until.is_some())
                .map(|s| s.id().to_string())
                .collect(),
            last_send: self.last_send.clone(),
            waiting: self.waiting.clone().or_else(|| self.start.asks.clone()),
            state_since_ms: self.since_ms,
            started_at_ms: self.started.ms,
            permission_mode: self.permission_mode,
            last_prompt: self.last_prompt.clone(),
            first_prompt: self.first_prompt.clone(),
            stopped_by: None,
            tagged: false,
            waiting_for: self.waiting_for.clone(),
            parent_session_id: None,
            is_lead: false,
            claude_name: None,
            step: self.step.clone().filter(|_| self.running),
            retry: self.retry.clone().filter(|_| self.running),
            in_background: InBackground::of(&self.still_runs),
            resting: false,
            gist: self.gist.clone(),
            agent: self.agent,
            last_lines: None,
        }
    }

    fn snapshot(&self, reset: bool) -> PtyOut {
        PtyOut::Snapshot {
            pty_id: self.pty_id,
            offset: self.offset,
            bytes: self.scrollback.snapshot().into(),
            reset,
        }
    }

    /// Take the smallest terminal among the viewers. Without one the size
    /// stays.
    fn fit(&mut self, now: Moment) {
        let sizes = || self.slots.iter().filter_map(|s| s.joined.size);
        let (cols, rows) = (sizes().map(|s| s.0).min(), sizes().map(|s| s.1).min());
        let (Some(cols), Some(rows)) = (cols, rows) else {
            return;
        };
        if (cols, rows) != (self.cols, self.rows) {
            (self.cols, self.rows) = (cols, rows);
            self.grid.resize(cols, rows);
            self.loose_since = Some(now.at);
            self.quiet_for(REDRAW_WINDOW, now);
        }
    }

    /// Claude has something to do. What it showed before is not an answer.
    fn ask(&mut self) {
        self.asked = true;
        if !self.running {
            self.last_output = None;
        }
    }

    fn quiet_for(&mut self, window: Duration, now: Moment) {
        self.quiet_until = self.quiet_until.max(Some(now.at + window));
    }

    fn join(&mut self, joining: Joining, now: Moment) {
        let known = self.slots.iter().position(|s| s.id() == joining.viewer.id);
        let before = known.map(|at| self.slots.remove(at));
        let mut slot = Slot::new(joining);
        slot.typing_until = before.and_then(|slot| slot.typing_until);
        if slot.shows_terminal() {
            slot.behind = slot.joined.out.try_send(self.snapshot(false)).is_err();
        }
        // In the same place: nobody should see somebody move.
        let at = known.unwrap_or(self.slots.len());
        self.slots.insert(at, slot);
        self.fit(now);
    }

    /// Bring viewers with room again up to date; forget those that are gone.
    fn catch_up(&mut self) {
        if !self.slots.iter().any(|s| s.behind && s.has_room()) {
            return;
        }
        let snapshot = self.snapshot(true);
        for slot in self.slots.iter_mut().filter(|s| s.behind && s.has_room()) {
            slot.behind = slot.joined.out.try_send(snapshot.clone()).is_err();
        }
    }

    fn hooks_overdue(&self, now: Moment) -> bool {
        now.at.saturating_duration_since(self.started.at) >= HOOKS_OVERDUE
    }

    fn working(&self, now: Moment) -> bool {
        if self.waiting.is_some() || self.start.asks.is_some() {
            return false;
        }
        if !self.agent.is_claude() {
            return self.in_turn;
        }
        if let Some(spinning) = self.spinning {
            return spinning;
        }
        self.asked
            && self
                .last_output
                .is_some_and(|at| now.at.saturating_duration_since(at) < RUNNING_WINDOW)
    }
}

impl Session {
    /// Update the activity state. True when it changed.
    fn settle(&mut self, now: Moment) -> bool {
        let working = self.working(now);
        if std::mem::replace(&mut self.running, working) == working {
            return false;
        }
        self.since_ms = now.ms;
        true
    }

    fn wait_for(&mut self, reason: Option<WaitReason>, detail: Option<&str>, now: Moment) -> bool {
        let detail = detail.and_then(clean_detail);
        let same = match (&self.waiting, reason) {
            (None, None) => true,
            (Some(old), Some(reason)) => old.reason == reason && old.detail == detail,
            _ => false,
        };
        if same {
            return false;
        }
        self.waiting = reason.map(|reason| Waiting {
            reason,
            detail,
            since_ms: now.ms,
            at_start: false,
            key: None,
        });
        self.since_ms = now.ms;
        self.settle(now);
        true
    }

    /// Another agent than Claude: `asks` is what stands where its input box
    /// belongs.
    fn asks_on_screen(&mut self, asks: Option<&str>, has_box: bool, now: Moment) -> bool {
        let waits = self.waiting.as_ref().map(|w| w.reason);
        match asks {
            Some(_) => self.wait_for(Some(WaitReason::Question), asks, now),
            None => {
                has_box && waits.is_some_and(|w| w.needs_answer()) && self.wait_for(None, None, now)
            }
        }
    }

    /// As Claude would show it, see [`super::agents::screen`].
    fn screen(&self) -> Screen {
        screen::as_claudes(self.agent, self.grid.screen())
    }

    fn rows(&self) -> Vec<String> {
        match self.agent.is_claude() {
            true => self.grid.lines(),
            false => self.screen().rows,
        }
    }

    fn start_is_over(&mut self) {
        self.start = Start {
            over: true,
            had_box: self.start.had_box,
            ..Start::default()
        };
    }

    /// `asks` is the question on the screen. True when it changed.
    fn start_asks(&mut self, asks: Option<String>, now: Moment) -> bool {
        let asks = asks.as_deref().and_then(clean_detail);
        let before = self.start.asks.as_ref().and_then(|w| w.detail.as_ref());
        if before == asks.as_ref() {
            return false;
        }
        self.start.asks = asks.map(|title| Waiting {
            reason: WaitReason::Question,
            detail: Some(title),
            since_ms: now.ms,
            at_start: true,
            key: None,
        });
        self.since_ms = now.ms;
        self.settle(now);
        true
    }

    fn hook(&mut self, event: &HookEvent, now: Moment) -> bool {
        self.hooked = true;
        match event.event.as_str() {
            _ if event.subagent => {}
            "UserPromptSubmit" => self.in_turn = true,
            "Stop" | "StopFailure" | "Interrupt" | "SessionEnd" => self.in_turn = false,
            _ => {}
        }
        let waiting = self.waiting.as_ref();
        let must_answer = waiting.is_some_and(|w| w.reason.needs_answer());
        let detail = event.detail.as_deref();
        match event.event.as_str() {
            "PermissionRequest" => self.wait_for(event.reason, detail, now),
            // Another tool may finish while the question is still open.
            "PostToolUse" | "PostToolUseFailure" => {
                let answered = waiting.is_some_and(|w| {
                    // An approved plan comes without its title.
                    let same = w.reason == WaitReason::Plan && detail.is_none()
                        || w.detail == detail.and_then(clean_detail);
                    Some(w.reason) == event.reason && same
                });
                answered && self.wait_for(None, None, now)
            }
            _ if event.subagent => false,
            "Notification" => !must_answer && self.wait_for(event.reason, detail, now),
            "Stop" => {
                self.gist = event.gist.clone();
                let left = std::mem::replace(&mut self.still_runs, event.still_runs.clone());
                self.wait_for(Some(WaitReason::Done), None, now) || left != event.still_runs
            }
            "StopFailure" => {
                let before = self.waiting.as_ref().and_then(|w| w.key);
                let key = event.key.filter(|_| self.on_saved_key);
                let changed = self.wait_for(Some(WaitReason::Failed), None, now);
                if let Some(waiting) = &mut self.waiting {
                    waiting.key = key;
                }
                changed || key != before
            }
            "Interrupt" => self.wait_for(None, None, now),
            "SessionEnd" => {
                let left = std::mem::take(&mut self.still_runs);
                self.wait_for(None, None, now) || !left.is_empty()
            }
            // A prompt queued behind an open question does not answer it.
            "UserPromptSubmit" => {
                self.asked = true;
                let asked = self.start.asks.is_some();
                self.start_is_over();
                !must_answer && self.wait_for(None, None, now) || asked
            }
            _ => false,
        }
    }
}

/// Clean sizes from a client: a hidden panel may report zero.
pub(super) fn usable((cols, rows): (u16, u16)) -> (u16, u16) {
    (cols.max(2), rows.max(1))
}

impl State {
    fn live(&self, id: &str, session: &Session) -> LiveSession {
        self.now(session.live(id, self.sharing.is_shared(id)))
    }

    /// With what is known elsewhere, and may change while it rests.
    fn now(&self, mut live: LiveSession) -> LiveSession {
        let id = &*live.chat_session_id;
        live.shared = self.sharing.is_shared(id);
        live.tagged = self.is_tagged(id, LOCAL_VIEWER);
        if let Some(home) = self.sharing.home(id) {
            live.parent_session_id = home.parent_session_id.clone();
            live.is_lead = home.is_lead;
            live.claude_name = home.claude_name.clone();
        }
        live
    }

    fn is_tagged(&self, id: &str, person: &str) -> bool {
        let tagged = self.tagged.get(id);
        tagged.is_some_and(|tagged| tagged.iter().any(|one| one == person))
    }

    fn has_looked(&mut self, id: &str, person: &str) -> bool {
        let Some(tagged) = self.tagged.get_mut(id) else {
            return false;
        };
        let before = tagged.len();
        tagged.retain(|one| one != person);
        let looked = tagged.len() != before;
        if tagged.is_empty() {
            self.tagged.remove(id);
        }
        looked
    }
}

impl Hub {
    pub fn new(default_shared: bool) -> Self {
        Self {
            state: Mutex::new(State {
                sharing: Sharing::new(default_shared),
                ..State::default()
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn insert(&self, id: &str, started: Started, now: Moment) {
        let (cols, rows) = started.size;
        let mut senders = Senders::default();
        if let Some((prompt, sender)) = &started.asked {
            senders.sending(prompt, sender, now);
        }
        let mut state = self.lock();
        state.resting.remove(id);
        state.sessions.insert(
            id.to_string(),
            Session {
                agent: started.agent,
                workspace_id: started.workspace_id,
                pty_id: started.pty_id,
                cols,
                rows,
                slots: Vec::new(),
                scrollback: Scrollback::new(SCROLLBACK_BYTES),
                grid: Grid::new(cols, rows),
                loose_since: Some(now.at),
                offset: 0,
                scanner: Scanner::default(),
                modes: Modes::default(),
                running: false,
                spinning: None,
                last_output: None,
                quiet_until: None,
                asked: started.asked.is_some(),
                in_turn: false,
                last_send: None,
                waiting: None,
                start: Start::default(),
                hooked: false,
                expects_hooks: started.expects_hooks,
                signs_in: started.signs_in,
                on_saved_key: started.on_saved_key,
                since_ms: now.ms,
                started: now,
                permission_mode: started.permission_mode,
                senders,
                decisions: Decisions::default(),
                last_prompt: started.last_prompt,
                first_prompt: started.first_prompt,
                waiting_for: Vec::new(),
                step: None,
                retry: None,
                still_runs: Vec::new(),
                gist: None,
                look_again: None,
                stopped: None,
                goes_to_rest: false,
                side: Side::default(),
            },
        );
    }

    /// Let a viewer in and queue what is on the screen. Gives `joining` back
    /// with the reason when it can't join.
    #[allow(clippy::result_large_err)]
    pub fn join(
        &self,
        id: &str,
        mut joining: Joining,
        now: Moment,
    ) -> Result<LiveSession, (JoinError, Joining)> {
        joining.size = joining.size.map(usable);
        let mut state = self.lock();
        if !joining.viewer.is_local() && !state.sharing.is_shared(id) {
            return Err((JoinError::NotShared, joining));
        }
        let person = joining.viewer.person();
        let session = state.sessions.get_mut(id);
        let Some(session) = session.filter(|s| !s.goes_to_rest) else {
            return Err((JoinError::NotRunning, joining));
        };
        session.join(joining, now);
        state.has_looked(id, &person);
        Ok(state.live(id, &state.sessions[id]))
    }

    /// Output from the process. True when the activity state changed.
    pub fn output(&self, id: &str, pty_id: u64, bytes: &[u8], now: Moment) -> bool {
        let mut state = self.lock();
        let Some(s) = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id) else {
            return false;
        };
        // Before the new bytes, which then follow as data.
        s.catch_up();
        s.scrollback.push(bytes);
        s.loose_since = Some(now.at);
        if !s.start.over {
            s.start.drew = Some(now.at);
        } else if !s.agent.is_claude() && s.look_again.is_none() {
            // Nothing but the screen tells that it asks something.
            s.look_again = Some(now.at + LOOK_EVERY);
        }
        if s.agent.is_claude() {
            s.side.drew(bytes, now.at);
        }
        s.offset += bytes.len() as u64;
        let (modes, spinning, grid) = (&mut s.modes, &mut s.spinning, &mut s.grid);
        let mut went_to_work = false;
        s.scanner.feed(bytes, |piece| {
            modes.apply(&piece);
            grid.apply(&piece);
            if let Piece::Osc(content) = piece
                && let Some(title) = title_of(content)
            {
                match title_says_working(&title) {
                    Some(true) => {
                        went_to_work |= *spinning != Some(true);
                        *spinning = Some(true);
                    }
                    // Titles count from the first turning glyph on.
                    Some(false) if spinning.is_some() => {
                        went_to_work = false;
                        *spinning = Some(false);
                    }
                    _ => {}
                }
            }
        });
        if s.quiet_until.is_none_or(|until| now.at >= until) {
            s.last_output = Some(now.at);
        }
        let data = PtyOut::Data {
            pty_id,
            offset: s.offset,
            bytes: Arc::from(bytes),
        };
        s.slots.retain_mut(|slot| {
            if slot.behind || !slot.shows_terminal() {
                return !slot.joined.out.is_closed();
            }
            match slot.joined.out.try_send(data.clone()) {
                Ok(()) => true,
                Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                    slot.behind = true;
                    true
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => false,
            }
        });
        // Turning again after it stood still: the question was answered.
        if went_to_work && s.wait_for(None, None, now) {
            return true;
        }
        s.settle(now)
    }

    /// A note from Claude's hooks. True when the session changed.
    pub(super) fn hook(&self, id: &str, pty_id: u64, event: &HookEvent, now: Moment) -> bool {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id);
        session.is_some_and(|s| s.hook(event, now))
    }

    /// What is known about the decisions in a session that runs.
    pub(super) fn decisions<T>(
        &self,
        id: &str,
        use_it: impl FnOnce(&mut Decisions) -> T,
    ) -> Option<T> {
        let mut state = self.lock();
        Some(use_it(&mut state.sessions.get_mut(id)?.decisions))
    }

    /// Claude received `text`: when it was sent, and by whom.
    pub(super) fn prompt(&self, id: &str, pty_id: u64, text: String, now: Moment) -> Prompt {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id);
        let sent = session.and_then(|s| s.senders.take(&text, now));
        Prompt::new(text, sent, now)
    }

    /// The same for a prompt that the agent will report once more.
    pub(super) fn prompt_ahead(&self, id: &str, pty_id: u64, text: String, now: Moment) -> Prompt {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id);
        let sent = session.and_then(|s| s.senders.ahead(&text, now));
        Prompt::new(text, sent, now)
    }

    /// A prompt is in the history now; `is_work` when it is no command. True
    /// when the session still runs.
    pub(super) fn recorded(
        &self,
        id: &str,
        pty_id: u64,
        prompt: LastPrompt,
        is_work: bool,
    ) -> bool {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id);
        session.is_some_and(|s| {
            if is_work {
                s.first_prompt.get_or_insert_with(|| prompt.clone());
            }
            s.last_prompt = Some(prompt);
            true
        })
    }

    /// Input from a viewer. Fails unless it watches the session. True when
    /// who is typing or who sent last changed.
    pub fn has_open(&self, id: &str, viewer_id: &str) -> bool {
        let state = self.lock();
        let session = state.sessions.get(id);
        session.is_some_and(|s| s.slots.iter().any(|slot| slot.id() == viewer_id))
    }

    pub fn input(
        &self,
        id: &str,
        viewer_id: &str,
        data: &[u8],
        now: Moment,
    ) -> Result<bool, String> {
        let mut state = self.lock();
        let s = state.sessions.get_mut(id).ok_or(NOT_FOUND)?;
        let at = match &s.waiting {
            Some(waiting) if waiting.reason.needs_answer() => Keyboard::Question,
            None if s.expects_hooks && !s.hooked && !s.hooks_overdue(now) => Keyboard::Start,
            _ => Keyboard::Prompt,
        };
        s.senders.row = s.cols.into();
        let slot = s
            .slots
            .iter_mut()
            .find(|slot| slot.id() == viewer_id)
            .ok_or(NOT_FOUND)?;
        let (senders, viewer) = (&mut s.senders, &slot.joined.viewer);
        let decisions = &mut s.decisions;
        let input = slot.input.feed(data, |key| {
            senders.key(key, viewer, at, now);
            decisions.key(key, viewer, now);
        });
        let was_typing = slot.typing_until.is_some();
        if input.sent && !input.typed_after_send {
            slot.typing_until = None;
        } else if input.typed {
            slot.typing_until = Some(now.at + TYPING_WINDOW);
        }
        let mut changed = was_typing != slot.typing_until.is_some();
        if input.sent {
            let viewer = slot.joined.viewer.clone();
            s.last_send = Some(LastSend {
                viewer,
                at_ms: now.ms,
            });
            s.ask();
            changed = true;
        }
        s.quiet_for(ECHO_WINDOW, now);
        Ok(changed)
    }

    /// How long output may wait for more. Nobody sees a terminal that nobody
    /// shows, but what is written into it waits for its answer.
    pub(super) fn pace(&self, id: &str, written_ago: Duration) -> Duration {
        if written_ago < ECHO_WINDOW {
            return FLUSH_INTERVAL;
        }
        let state = self.lock();
        let session = state.sessions.get(id);
        match session.is_some_and(|s| s.slots.iter().any(Slot::shows_terminal)) {
            true => STREAM_INTERVAL,
            false => UNSEEN_INTERVAL,
        }
    }

    /// Whether somebody typed something and has not sent it yet.
    pub fn has_draft(&self, id: &str) -> bool {
        let state = self.lock();
        let session = state.sessions.get(id);
        session.is_some_and(|s| s.senders.has_draft())
    }

    /// `text` is about to be sent for `sender`, who may not be watching.
    pub fn sending(&self, id: &str, text: &str, sender: &Viewer, now: Moment) {
        if let Some(s) = self.lock().sessions.get_mut(id) {
            s.senders.sending(text, sender, now);
        }
    }

    /// It was not, or nobody can tell.
    pub(super) fn not_sent(&self, id: &str) {
        if let Some(s) = self.lock().sessions.get_mut(id) {
            s.senders.not_sent();
        }
    }

    /// How many prompts that the app sent Claude has reported.
    pub(super) fn taken(&self, id: &str) -> u64 {
        let state = self.lock();
        state.sessions.get(id).map_or(0, |s| s.senders.taken)
    }

    /// Forget keys that looked like a draft, unless one came within `quiet`.
    pub(super) fn forget_draft(&self, id: &str, quiet: Duration) -> bool {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id);
        session.is_some_and(|s| s.senders.forget_draft(quiet))
    }

    /// A prompt was sent for `sender`.
    pub fn sent(&self, id: &str, sender: Viewer, now: Moment) {
        if let Some(s) = self.lock().sessions.get_mut(id) {
            s.ask();
            s.last_send = Some(LastSend {
                viewer: sender,
                at_ms: now.ms,
            });
        }
    }

    pub fn resize(
        &self,
        id: &str,
        viewer_id: &str,
        cols: u16,
        rows: u16,
        now: Moment,
    ) -> Result<bool, String> {
        let mut state = self.lock();
        let s = state.sessions.get_mut(id).ok_or(NOT_FOUND)?;
        let slot = s
            .slots
            .iter_mut()
            .find(|slot| slot.id() == viewer_id)
            .ok_or(NOT_FOUND)?;
        if slot.shows_terminal() {
            slot.joined.size = Some(usable((cols, rows)));
        }
        let before = (s.cols, s.rows);
        s.fit(now);
        Ok(before != (s.cols, s.rows))
    }

    /// True when the viewer was watching.
    pub fn leave(&self, id: &str, viewer_id: &str, now: Moment) -> bool {
        self.lock()
            .sessions
            .get_mut(id)
            .is_some_and(|s| s.drop_viewers(now, |slot| slot.id() == viewer_id))
    }

    /// Take a viewer out of every session. Returns the ones it was in.
    pub fn viewer_left(&self, viewer_id: &str, now: Moment) -> Vec<String> {
        let mut state = self.lock();
        let mut left = Vec::new();
        for (id, s) in &mut state.sessions {
            if s.drop_viewers(now, |slot| slot.id() == viewer_id) {
                left.push(id.clone());
            }
        }
        left
    }

    pub fn is_shared(&self, id: &str) -> bool {
        self.lock().sharing.is_shared(id)
    }

    pub(super) fn sharing<T>(&self, use_it: impl FnOnce(&mut Sharing) -> T) -> T {
        use_it(&mut self.lock().sharing)
    }

    /// Whoever may not be in a session any more is out of it at once.
    pub(super) fn share(
        &self,
        change: impl FnOnce(&mut Sharing) -> Vec<Changed>,
        now: Moment,
    ) -> Vec<Changed> {
        let mut state = self.lock();
        let changed = change(&mut state.sharing);
        for session in changed.iter().filter(|session| !session.shared) {
            if let Some(s) = state.sessions.get_mut(&session.chat_session_id) {
                s.drop_viewers(now, |slot| !slot.joined.viewer.is_local());
            }
        }
        changed
    }

    /// Who is where, of all sessions that run.
    pub(super) fn places(&self) -> Vec<Place> {
        let state = self.lock();
        let mut all: Vec<_> = state.sessions.iter().collect();
        all.sort_by_key(|(_, s)| s.pty_id);
        let places = all.into_iter().flat_map(|(id, s)| {
            let shared = state.sharing.is_shared(id);
            s.slots.iter().map(move |slot| Place {
                chat_session_id: id.clone(),
                workspace_id: s.workspace_id.clone(),
                state: match slot.typing_until {
                    Some(_) => "typing",
                    None => "looking",
                },
                viewer_id: slot.id().to_string(),
                shared,
            })
        });
        places.collect()
    }

    pub(super) fn workspace_of(&self, id: &str) -> Option<String> {
        Some(self.lock().sharing.home(id)?.workspace_id.clone())
    }

    /// The lead that opened a session.
    pub(super) fn parent(&self, id: &str) -> Option<String> {
        self.lock().sharing.home(id)?.parent_session_id.clone()
    }

    pub(super) fn is_tagged(&self, id: &str, viewer: &Viewer) -> bool {
        let state = self.lock();
        !state.tagged.is_empty() && state.is_tagged(id, &viewer.person())
    }

    /// These people were tagged and don't have the session open.
    pub(super) fn tag(&self, id: &str, people: Vec<String>) -> bool {
        if people.is_empty() {
            return false;
        }
        let mut state = self.lock();
        let tagged = state.tagged.entry(id.to_string()).or_default();
        let before = tagged.len();
        for person in people {
            if !tagged.contains(&person) {
                tagged.push(person);
            }
        }
        tagged.len() != before
    }

    /// Whose answer the session needs: `people`, and what `keep` leaves of
    /// those before. True when that changed.
    pub(super) fn waits_for(
        &self,
        id: &str,
        pty_id: u64,
        people: Vec<Asked>,
        keep: impl FnOnce(&mut Vec<Asked>),
    ) -> bool {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id);
        let Some(session) = session else { return false };
        let mut all = session.waiting_for.clone();
        keep(&mut all);
        for one in people {
            if !all.contains(&one) {
                all.push(one);
            }
        }
        let changed = all != session.waiting_for;
        session.waiting_for = all;
        changed
    }

    /// True when they were tagged there.
    /// The sessions that work, and the process of each. The others have no
    /// step.
    pub(super) fn working(&self) -> Vec<(String, u64)> {
        let mut state = self.lock();
        let mut working = Vec::new();
        for (id, session) in &mut state.sessions {
            match session.running {
                true => working.push((id.clone(), session.pty_id)),
                false => (session.step, session.retry) = (None, None),
            }
        }
        working
    }

    /// These are over. Claude says so only at the end of its next turn, and
    /// there is none when a person stopped them. True when that is news.
    pub(super) fn no_longer_runs(&self, id: &str, over: &[&str]) -> bool {
        let mut state = self.lock();
        let Some(session) = state.sessions.get_mut(id) else {
            return false;
        };
        let before = session.still_runs.len();
        session
            .still_runs
            .retain(|one| !over.contains(&one.id.as_str()));
        session.still_runs.len() < before
    }

    /// True when that is something else.
    pub(super) fn set_step(
        &self,
        id: &str,
        pty_id: u64,
        step: Option<ClaudeStep>,
        retry: Option<Retry>,
    ) -> bool {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id);
        let Some(session) = session.filter(|session| session.pty_id == pty_id) else {
            return false;
        };
        let is_new = session.step != step || session.retry != retry;
        let changed = session.running && is_new;
        (session.step, session.retry) = (step, retry);
        changed
    }

    pub(super) fn has_looked(&self, id: &str, viewer: &Viewer) -> bool {
        self.lock().has_looked(id, &viewer.person())
    }

    /// Whoever sits here is called `me` from now on. Returns the sessions
    /// that show it.
    pub(super) fn renamed(&self, before: &[Viewer], now: &Viewer) -> Vec<String> {
        let mut renamed = Vec::new();
        let state = &mut *self.lock();
        let persons: Vec<String> = before.iter().map(Viewer::person).collect();
        for person in state.tagged.values_mut().flatten() {
            if persons.contains(person) {
                *person = now.person();
            }
        }
        for (id, session) in &mut state.sessions {
            let slots = session.slots.iter_mut().map(|s| &mut s.joined.viewer);
            let sender = session.last_send.iter_mut().map(|send| &mut send.viewer);
            let mut changed = false;
            for viewer in slots.chain(sender) {
                if viewer.is_same_guest(now) {
                    let was = viewer.clone();
                    viewer.look_like(now);
                    changed |= *viewer != was;
                }
            }
            for asked in &mut session.waiting_for {
                let is_asked = |one: &Viewer| (&one.name, &one.role) == (&asked.name, &asked.role);
                if before.iter().any(is_asked) {
                    asked.name.clone_from(&now.name);
                    asked.role.clone_from(&now.role);
                    changed = true;
                }
            }
            if changed {
                renamed.push(id.clone());
            }
        }
        renamed
    }

    /// Turning sharing off takes every other machine out at once.
    pub fn set_shared(&self, id: &str, shared: bool, now: Moment) -> Option<LiveSession> {
        self.share(|sharing| sharing.set(id, shared), now);
        self.get(id)
    }

    /// One that rests is there too.
    pub fn get(&self, id: &str) -> Option<LiveSession> {
        let state = self.lock();
        match state.sessions.get(id) {
            Some(session) => Some(state.live(id, session)),
            None => Some(state.now(state.resting.get(id)?.clone())),
        }
    }

    /// Those that rest.
    pub(super) fn resting(&self) -> Vec<LiveSession> {
        let state = self.lock();
        let all = state.resting.values();
        all.map(|live| state.now(live.clone())).collect()
    }

    /// The process `pty_id` is about to end for a rest. Nobody can join it any
    /// more. False when somebody looks at it or it works.
    pub(super) fn goes_to_rest(&self, id: &str, pty_id: u64) -> bool {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id);
        let Some(s) = session.filter(|s| s.slots.is_empty() && !s.running) else {
            return false;
        };
        s.goes_to_rest = true;
        true
    }

    /// The process did not end.
    pub(super) fn stays(&self, id: &str, pty_id: u64) {
        let mut state = self.lock();
        let session = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id);
        if let Some(session) = session {
            session.goes_to_rest = false;
        }
    }

    /// They are over, instead of resting. Returns how they ended.
    pub(super) fn end_rest(
        &self,
        by: Option<&Viewer>,
        is_it: impl Fn(&LiveSession) -> bool,
        now: Moment,
    ) -> Vec<LiveSession> {
        let mut state = self.lock();
        let ids = state.resting.values().filter(|live| is_it(live));
        let ids: Vec<_> = ids.map(|live| live.chat_session_id.clone()).collect();
        let ended = ids.iter().filter_map(|id| state.resting.remove(id));
        let ended: Vec<_> = ended.collect();
        let exited = |live| LiveSession {
            state: ActivityState::Exited,
            waiting: None,
            resting: false,
            stopped_by: by.cloned(),
            state_since_ms: now.ms,
            ..state.now(live)
        };
        ended.into_iter().map(exited).collect()
    }

    pub fn list(&self) -> Vec<LiveSession> {
        let state = self.lock();
        let mut all: Vec<_> = state
            .sessions
            .iter()
            .map(|(id, s)| state.live(id, s))
            .chain(state.resting.values().map(|live| state.now(live.clone())))
            .collect();
        all.sort_by_key(|s| s.pty_id);
        all
    }

    /// Whether the program can take a prompt: it marks pastes as such, and
    /// its first hook has run. Before that Claude may show its warning about
    /// bypassed permissions, where Enter means "No, exit". Where hooks are
    /// turned off none comes, and the screen has to do.
    pub fn takes_prompt(&self, id: &str, now: Moment) -> bool {
        let state = self.lock();
        let session = state.sessions.get(id);
        session.is_some_and(|s| {
            let is_late = now.at >= s.started.at + BOX_WAIT;
            // The others may still ask whether to trust the folder, and Enter
            // would answer that.
            let does_without = is_late && !s.signs_in && s.agent.is_claude();
            let is_drawn = s.start.had_box || does_without;
            is_drawn
                && s.modes.is_on(BRACKETED_PASTE)
                && (s.hooked || !s.expects_hooks || s.hooks_overdue(now))
        })
    }

    /// Whether Claude's hooks reach us and what they last said.
    pub fn waiting(&self, id: &str) -> Option<(bool, Option<WaitReason>)> {
        let state = self.lock();
        let s = state.sessions.get(id)?;
        Some((s.hooked, s.waiting.as_ref().map(|w| w.reason)))
    }

    /// Output position, and the output after `since` as far as it is kept
    /// (at most `limit` bytes).
    pub fn output_since(&self, id: &str, since: u64, limit: usize) -> Option<(u64, Vec<u8>)> {
        let state = self.lock();
        let s = state.sessions.get(id)?;
        let len = usize::try_from(s.offset.saturating_sub(since)).unwrap_or(usize::MAX);
        Some((s.offset, s.scrollback.tail(len.min(limit))))
    }

    /// The rows on the screen, from the top.
    pub(super) fn screen(&self, id: &str) -> Option<Vec<String>> {
        self.lock().sessions.get(id).map(Session::rows)
    }

    pub(super) fn input_box(&self, id: &str) -> Option<InputBox> {
        let look = |s: &Session| (s.screen(), s.senders.has_draft());
        let (screen, is_typed) = self.lock().sessions.get(id).map(look)?;
        let input_box = InputBox::read(&screen)?;
        if let Some(s) = self.lock().sessions.get_mut(id) {
            s.start.had_box = true;
        }
        Some(match is_typed {
            true => input_box,
            false => input_box.without_hint(),
        })
    }

    /// The box when it is higher than the screen, see [`InputBox::higher_than`].
    pub(super) fn high_box(&self, id: &str) -> Option<InputBox> {
        InputBox::higher_than(&self.screen(id)?)
    }

    pub(super) fn can_go_aside(&self, id: &str) -> bool {
        if self.other_agent(id).is_some() {
            // Ctrl+S does something else there.
            return false;
        }
        let rows = self.screen(id);
        self.input_box(id)
            .zip(rows)
            .is_some_and(|(shown, rows)| shown.can_go_aside(&rows))
    }

    /// Which agent runs, if it is not Claude.
    pub(super) fn other_agent(&self, id: &str) -> Option<SessionAgent> {
        let agent = self.lock().sessions.get(id)?.agent;
        (!agent.is_claude()).then_some(agent)
    }

    /// Whether another agent than Claude asks something right now.
    pub(super) fn asks_on_screen(&self, id: &str) -> bool {
        let shown = |s: &Session| (s.agent, s.rows());
        let shown = self.lock().sessions.get(id).map(shown);
        shown.is_some_and(|(agent, rows)| screen::asks(agent, &rows).is_some())
    }

    /// The permission mode that Claude shows below its input box.
    pub(super) fn mode(&self, id: &str) -> Option<&'static str> {
        if self.other_agent(id).is_some() {
            return None;
        }
        mode::shown_in(InputBox::footer(&self.screen(id)?)?)
    }

    /// Whether what Claude asks before it takes prompts is behind it. Looks
    /// for the input box now: nobody may have looked since it was drawn.
    pub(super) fn has_begun(&self, id: &str) -> bool {
        let is_over = |s: &Session| s.start.over || s.start.had_box;
        self.lock().sessions.get(id).is_some_and(is_over) || self.input_box(id).is_some()
    }

    /// For scripts that draw no box.
    #[cfg(test)]
    pub(super) fn begin(&self, id: &str) {
        self.lock().sessions.get_mut(id).unwrap().start_is_over();
    }

    /// Whether this run has an input box that we recognise, on the screen or
    /// behind something else.
    pub(super) fn has_box(&self, id: &str) -> bool {
        let state = self.lock();
        let session = state.sessions.get(id);
        session.is_some_and(|s| s.start.had_box || s.signs_in)
    }

    /// Whether it runs, and signs in in another way than with the key that
    /// Owlroom keeps. A key that comes into use now is not for this run.
    pub fn runs_without_key(&self, id: &str) -> bool {
        let state = self.lock();
        state.sessions.get(id).is_some_and(|s| !s.on_saved_key)
    }

    /// Let time pass: catch slow viewers up, expire typing, settle activity.
    /// Returns the sessions whose state changed.
    pub fn tick(&self, now: Moment) -> Vec<String> {
        let mut changed = self.look_at_starts(now);
        self.look_at_sides(now.at);
        let mut to_pack = PACKED_PER_TICK;
        for (id, s) in &mut self.lock().sessions {
            s.catch_up();
            let is_quiet = |since: Instant| now.at >= since + PACK_AFTER;
            if to_pack > 0 && s.slots.is_empty() && s.loose_since.is_some_and(is_quiet) {
                s.loose_since = None;
                s.scrollback.pack();
                s.grid.pack();
                to_pack -= 1;
            }
            let gone = s.drop_viewers(now, |slot| slot.joined.out.is_closed());
            let mut typing_ended = false;
            for slot in &mut s.slots {
                if slot.typing_until.is_some_and(|until| now.at >= until) {
                    slot.typing_until = None;
                    typing_ended = true;
                }
            }
            let moved = s.settle(now);
            if (gone || typing_ended || moved) && !changed.contains(id) {
                changed.push(id.clone());
            }
        }
        changed
    }

    /// Claude got an answer that nobody typed. It may ask on in its terminal
    /// without a word to us.
    pub(super) fn answered(&self, id: &str, now: Moment) {
        if let Some(session) = self.lock().sessions.get_mut(id) {
            session.look_again = Some(now.at + ANSWER_TAKEN);
        }
    }

    /// Read the screens of the sessions that may ask something at the start,
    /// or after an answer.
    fn look_at_starts(&self, now: Moment) -> Vec<String> {
        let is_drawn = |s: &Session| s.start.drew.is_some_and(|at| now.at >= at + DRAWN);
        let mut screens = Vec::new();
        for (id, s) in &mut self.lock().sessions {
            let again = s.look_again.take_if(|at| now.at >= *at).is_some();
            if is_drawn(s) || again {
                s.start.drew = None;
                screens.push((id.clone(), s.pty_id, s.agent, s.screen()));
            }
        }
        let read = |(id, pty_id, agent, screen): (String, u64, SessionAgent, Screen)| {
            let over = InputBox::read(&screen).is_some();
            if !agent.is_claude() {
                let asks = screen::asks(agent, &screen.rows);
                return (id, pty_id, over, asks.clone(), asks);
            }
            let list = question::list_on(&screen.rows);
            // Such as how to log in: nothing but the terminal shows that one.
            let asks = question::title_on(&screen.rows).or_else(|| list.clone());
            (id, pty_id, over, asks, list)
        };
        let read: Vec<_> = screens.into_iter().map(read).collect();
        let mut state = self.lock();
        let mut changed = Vec::new();
        for (id, pty_id, over, asks, list) in read {
            let session = state.sessions.get_mut(&id);
            let Some(s) = session.filter(|s| s.pty_id == pty_id) else {
                continue;
            };
            if s.start.over && !s.agent.is_claude() {
                if s.asks_on_screen(list.as_deref(), over, now) {
                    changed.push(id);
                }
                continue;
            }
            if s.start.over {
                let is_new = s.waiting.is_none() && !over && list.is_some();
                if is_new && s.wait_for(Some(WaitReason::Question), list.as_deref(), now) {
                    changed.push(id);
                }
                continue;
            }
            if s.start_asks(asks, now) {
                changed.push(id);
            }
            if over {
                s.start.had_box = true;
                s.start_is_over();
            }
        }
        changed
    }

    fn look_at_sides(&self, now: Instant) {
        for s in self.lock().sessions.values_mut() {
            if s.side.is_due(now) {
                let rows = s.rows();
                s.side.saw(&rows, now);
            }
        }
    }

    /// What is known about the side question of a session that runs.
    pub(super) fn side<T>(&self, id: &str, use_it: impl FnOnce(&mut Side) -> T) -> Option<T> {
        let mut state = self.lock();
        Some(use_it(&mut state.sessions.get_mut(id)?.side))
    }

    pub(super) fn left_open(&self, now: Instant) -> Vec<LeftOpen> {
        let left = |(id, s): (&String, &mut Session)| {
            let is_watched = s.slots.iter().any(Slot::shows_terminal);
            let (question, may_be_read) = s.side.left_open(is_watched, now)?;
            Some(LeftOpen {
                session: id.clone(),
                question,
                may_be_read,
            })
        };
        self.lock().sessions.iter_mut().filter_map(left).collect()
    }

    /// When [`Self::tick`] is needed next; `None` while nothing can change
    /// by itself.
    pub fn next_tick(&self) -> Option<Duration> {
        let state = self.lock();
        let mut slots = state.sessions.values().flat_map(|s| &s.slots);
        if slots.any(|slot| slot.behind) {
            return Some(BEHIND_TICK);
        }
        let busy = |s: &Session| {
            s.running
                || s.start.drew.is_some()
                || s.look_again.is_some()
                || s.side.is_busy()
                || s.slots.iter().any(|t| t.typing_until.is_some())
                || (s.slots.is_empty() && s.loose_since.is_some())
        };
        state.sessions.values().any(busy).then_some(ACTIVITY_TICK)
    }

    /// The process is about to be ended by `by`, or by the app itself. The
    /// first one counts.
    pub fn stopping(&self, id: &str, pty_id: u64, by: Option<Viewer>) {
        let mut state = self.lock();
        if let Some(s) = state.sessions.get_mut(id).filter(|s| s.pty_id == pty_id) {
            s.stopped.get_or_insert(by);
        }
    }

    /// The process ended. Later output and joins no longer find the session.
    pub fn end(&self, id: &str, pty_id: u64, code: Option<i32>, now: Moment) -> Option<Ended> {
        let mut state = self.lock();
        if state.sessions.get(id)?.pty_id != pty_id {
            return None;
        }
        let mut session = state.live(id, state.sessions.get(id)?);
        let s = state.sessions.remove(id)?;
        let exit = PtyOut::Exit {
            pty_id,
            code: s.stopped.as_ref().map_or(code, |_| Some(STOPPED)),
            stopped_by: s.stopped.clone().flatten(),
        };
        let mut undelivered = Vec::new();
        for slot in &s.slots {
            let missed = if slot.behind {
                vec![s.snapshot(true), exit.clone()]
            } else if slot.joined.out.try_send(exit.clone()).is_err() {
                vec![exit.clone()]
            } else {
                continue;
            };
            undelivered.push((slot.joined.out.clone(), missed));
        }
        session.typing.clear();
        if s.goes_to_rest && s.stopped.is_none() {
            // It looks as before: also what nobody has read yet stays so.
            session.resting = true;
            (session.step, session.retry) = (None, None);
            state.resting.insert(id.to_string(), session.clone());
            return Some(Ended {
                session,
                undelivered,
            });
        }
        if !s.agent.is_claude() && s.stopped.is_none() && !s.start.had_box {
            session.last_lines = last_lines(&s.rows());
        }
        session.state = ActivityState::Exited;
        session.waiting = None;
        session.stopped_by = s.stopped.flatten();
        session.state_since_ms = now.ms;
        Some(Ended {
            session,
            undelivered,
        })
    }
}

/// Why a program did not open, in its own words.
fn last_lines(rows: &[String]) -> Option<String> {
    let said: Vec<&str> = rows.iter().map(|row| row.trim_end()).collect();
    let said: Vec<&str> = said.into_iter().filter(|row| !row.is_empty()).collect();
    let last = &said[said.len().saturating_sub(MAX_LAST_LINES)..];
    (!last.is_empty()).then(|| last.join("\n"))
}

impl Session {
    fn drop_viewers(&mut self, now: Moment, gone: impl Fn(&Slot) -> bool) -> bool {
        let before = self.slots.len();
        self.slots.retain(|slot| !gone(slot));
        let dropped = self.slots.len() != before;
        if dropped {
            self.fit(now);
        }
        dropped
    }
}

#[cfg(test)]
#[path = "hub_tests.rs"]
mod tests;
