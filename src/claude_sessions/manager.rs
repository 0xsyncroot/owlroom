//! Owns the `claude` processes and connects them to the [`Hub`].

use std::collections::HashMap;
use std::ffi::OsString;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, Weak};
use std::time::Duration;

use tokio::sync::{Notify, OwnedMutexGuard, watch};

use super::activity::Recorder;
use super::agents::SessionAgent;
use super::agents::launch::context_for;
use super::agents::scribe::{self, Scribe};
use super::by_whom;
use super::chat::{self, Chats};
use super::history;
use super::hook::{self, HookEvent};
use super::hub::{self, Hub, JoinError, Joining, Prompt, Started};
use super::input::is_only_answers;
use super::left_behind::LeftBehind;
use super::looks::Looks;
use super::pty::{self, Pty};
use super::question::HOST_DECIDES;
use super::reader::spawn_paced_reader;
use super::rest::{Before, Signs};
use super::tagging::By;
use super::team::Team;
use super::usage::Bookkeeper;
use super::{
    ActivityState, ClaudeHost, FIRST_PTY_ID, LOCAL_VIEWER, LastPrompt, LiveSession, Moment,
    NOT_FOUND, NativeCommand, OpenReply, OutSink, PtyOut, Viewer,
};
use crate::agent_mcp::bridge::{McpBridgeSession, Sink};
use crate::agent_mcp::protocol::{BridgePayload, BridgeResponse};
use crate::claude_sign_in;

/// Terminal size of a session nobody is looking at yet.
const UNSEEN_SIZE: (u16, u16) = (120, 40);
/// For storing where the transcript of a conversation is.
const SAVE_WAIT: Duration = Duration::from_secs(2);
/// How long to wait for a stopped process to be gone.
const STOP_WAIT: Duration = Duration::from_secs(5);
/// How long a viewer that fell behind gets to read the end.
const LAST_WORDS_WAIT: Duration = Duration::from_secs(15);

/// A running `claude`.
pub(super) struct Running {
    pub pty_id: u64,
    pub pty: Pty,
    /// Prompts go in one after the other, in the order they came.
    pub turn: tokio::sync::Mutex<()>,
    /// Held for one key press or one whole prompt, so they never mix.
    pub input: tokio::sync::Mutex<()>,
    pub left_behind: Mutex<LeftBehind>,
    /// Messages that go back into Claude's queue. It tells of them again.
    pub again: Mutex<Vec<String>>,
    /// Whether it may rest.
    pub signs: Signs,
    /// Where it runs.
    pub folder: String,
    workspace_id: String,
    /// Writes down what another agent than Claude says.
    scribe: Option<Arc<Scribe>>,
    ended: watch::Sender<bool>,
    /// Receives the hook notes of this process.
    _hooks: Option<McpBridgeSession>,
}

impl Running {
    async fn gone(&self) {
        // An error means that `self` is gone, which it is not.
        let _ = self.ended.subscribe().wait_for(|ended| *ended).await;
    }

    /// Returns once it is gone, or doesn't go.
    pub async fn end(self: &Arc<Self>) {
        self.kill().await;
        let gone = tokio::time::timeout(STOP_WAIT, self.gone());
        if gone.await.is_err() {
            tracing::warn!(target: "owlroom::pty", "Claude did not end in time");
        }
    }

    async fn kill(self: &Arc<Self>) {
        if let Some(pid) = self.pty.pid.filter(|_| !*self.ended.borrow()) {
            let running = self.clone();
            pty::kill(pid, move || running.pty.close(), self.gone()).await;
        }
    }
}

/// What a stop needs to know about a session that is still starting.
#[derive(Default)]
struct Starting {
    stopped: bool,
    stopped_workspaces: Vec<String>,
}

#[derive(Default)]
struct Processes {
    live: HashMap<String, Arc<Running>>,
    starting: HashMap<String, Starting>,
}

/// All Claude sessions of this machine.
pub struct ClaudeSessions {
    pub(super) hub: Hub,
    /// How others reached sessions before those rested.
    pub(super) before: Mutex<Before>,
    pub(super) chats: Chats,
    pub(super) activity: Recorder,
    pub(super) usage: Bookkeeper,
    pub(super) team: Arc<Team>,
    host: RwLock<Option<Arc<dyn ClaudeHost>>>,
    processes: Mutex<Processes>,
    /// One start at a time per session.
    start_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    next_pty_id: AtomicU64,
    /// Keeps `changed` calls in order.
    emitting: Mutex<()>,
    wake: Arc<Notify>,
    ticking: AtomicBool,
    /// Where tasks run that begin outside of one.
    runtime: OnceLock<tokio::runtime::Handle>,
    me: Weak<ClaudeSessions>,
    pub(super) looks: Arc<Looks>,
    /// Held while a session gets a name that no other has.
    naming: Mutex<()>,
    /// Held while the choices about sharing are written.
    keeping_choices: Mutex<()>,
    /// Of processes that run, or whose last words are still written down.
    scribes: Mutex<HashMap<String, Arc<Scribe>>>,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ClaudeSessions {
    /// `default_shared`: whether other machines see a session nobody made a
    /// choice about. True on a server without a window.
    pub fn new(default_shared: bool) -> Arc<Self> {
        let team = Arc::new(Team::default());
        Arc::new_cyclic(|me| Self {
            hub: Hub::new(default_shared),
            before: Mutex::default(),
            chats: Chats::default(),
            activity: Recorder::new(team.clone()),
            usage: Bookkeeper::default(),
            team,
            host: RwLock::default(),
            processes: Mutex::default(),
            start_locks: Mutex::default(),
            next_pty_id: AtomicU64::new(FIRST_PTY_ID),
            emitting: Mutex::default(),
            wake: Arc::default(),
            ticking: AtomicBool::new(false),
            runtime: OnceLock::new(),
            me: me.clone(),
            looks: Arc::default(),
            naming: Mutex::default(),
            keeping_choices: Mutex::default(),
            scribes: Mutex::default(),
        })
    }

    pub fn set_host(&self, host: Arc<dyn ClaudeHost>) {
        *self.host.write().unwrap_or_else(PoisonError::into_inner) = Some(host);
        self.restore_choices();
        self.usage_app_began();
    }

    pub(super) fn host(&self) -> Option<Arc<dyn ClaudeHost>> {
        self.host
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(super) fn naming(&self) -> MutexGuard<'_, ()> {
        lock(&self.naming)
    }

    pub(super) fn keeping_choices(&self) -> MutexGuard<'_, ()> {
        lock(&self.keeping_choices)
    }

    pub(super) fn weak(&self) -> Weak<Self> {
        self.me.clone()
    }

    pub(super) fn runtime(&self) -> Option<tokio::runtime::Handle> {
        let here = || tokio::runtime::Handle::try_current().ok();
        self.runtime.get().cloned().or_else(here)
    }

    /// Call it where tasks run.
    pub(super) fn keep_runtime(&self) {
        self.runtime.get_or_init(tokio::runtime::Handle::current);
    }

    /// Watch a session, starting Claude if it is not running. The first
    /// message on `out` is what is on the screen; live output follows without
    /// a gap. The same viewer opening again replaces its earlier `out`.
    pub async fn open(
        self: &Arc<Self>,
        id: &str,
        viewer: Viewer,
        cols: u16,
        rows: u16,
        out: OutSink,
    ) -> Result<OpenReply, String> {
        let size = Some((cols, rows));
        self.open_as(id, Joining { viewer, size, out }).await
    }

    /// Take part in a session without showing its terminal: the same as
    /// [`Self::open`], but `out` gets no output, and the size of the terminal
    /// is up to those who show it. Either call replaces the other.
    pub async fn open_without_terminal(
        self: &Arc<Self>,
        id: &str,
        viewer: Viewer,
        out: OutSink,
    ) -> Result<OpenReply, String> {
        let size = None;
        self.open_as(id, Joining { viewer, size, out }).await
    }

    async fn open_as(
        self: &Arc<Self>,
        id: &str,
        mut joining: Joining,
    ) -> Result<OpenReply, String> {
        self.know_home(id);
        joining.viewer = self.colored(joining.viewer);
        let viewer = &joining.viewer;
        let (viewer_id, is_local) = (viewer.id.clone(), viewer.is_local());
        let reply = |session, reused| OpenReply {
            session,
            reused,
            viewer_id: viewer_id.clone(),
        };
        let joining = match self.join(id, joining)? {
            Ok(session) => return Ok(reply(session, true)),
            Err(joining) => joining,
        };
        let turn = self.start_turn(id).await;
        let joining = match self.join(id, joining)? {
            Ok(session) => return Ok(reply(session, true)),
            Err(joining) => joining,
        };
        let (mut session, _) = self.start(turn, id, None, Some(joining)).await?;
        // Sharing may have ended while Claude started.
        if !is_local && !self.is_shared(id) {
            return Err(NOT_FOUND.to_string());
        }
        match self.hub.get(id) {
            Some(now) => session = now,
            // It ended at once; the viewer has its last words.
            None => session.state = ActivityState::Exited,
        }
        Ok(reply(session, false))
    }

    /// `Ok(Err(joining))` when there is no process to join.
    #[allow(clippy::result_large_err)]
    fn join(&self, id: &str, joining: Joining) -> Result<Result<LiveSession, Joining>, String> {
        match self.hub.join(id, joining, Moment::now()) {
            Ok(session) => {
                self.touched(id);
                Ok(Ok(session))
            }
            Err((JoinError::NotShared, _)) => Err(NOT_FOUND.to_string()),
            Err((JoinError::NotRunning, joining)) => Ok(Err(joining)),
        }
    }

    pub(super) async fn start_turn(&self, id: &str) -> OwnedMutexGuard<()> {
        let turn = {
            let mut locks = lock(&self.start_locks);
            locks.retain(|_, turn| Arc::strong_count(turn) > 1);
            locks.entry(id.to_string()).or_default().clone()
        };
        turn.lock_owned().await
    }

    /// Start Claude for `id`. `turn` proves nobody else is starting it.
    /// Returns the session as it began, and the prompt if it still has to be
    /// typed.
    pub(super) async fn start(
        self: &Arc<Self>,
        turn: OwnedMutexGuard<()>,
        id: &str,
        prompt: Option<(&str, &Viewer)>,
        first: Option<Joining>,
    ) -> Result<(LiveSession, Option<String>), String> {
        let host = self.host().ok_or("Claude sessions are not ready yet")?;
        self.keep_runtime();
        self.start_ticker();
        self.start_looks();
        let ticket = StartTicket::new(self.clone(), id);
        // The next agent has to know all that the last one said.
        self.is_written_down(id).await;
        let (workspace_id, command) = host.prepare(id, prompt.map(|(text, _)| text)).await?;
        let pty_id = self.next_pty_id.fetch_add(1, Ordering::Relaxed);
        let scribe = match command.other.clone() {
            Some(run) => {
                let (host, id) = (host.clone(), id.to_string());
                let known = move || scribe::read_before(&*host, &id, &run);
                let known = tokio::task::spawn_blocking(known).await;
                Scribe::new(&ticket.id, &command, known.unwrap_or_default())
            }
            None => None,
        };
        let notes = Arc::new(HookNotes {
            sessions: Arc::downgrade(self),
            id: id.to_string(),
            pty_id,
            prompts: history::recorder(Arc::downgrade(self), id.to_string(), pty_id),
            scribe: scribe.clone(),
        });
        let hooks = match McpBridgeSession::start(Arc::new(notes.clone())).await {
            Ok(hooks) => Some(hooks),
            Err(e) => {
                tracing::warn!(target: "owlroom::pty", "no session hooks: {e}");
                None
            }
        };
        let paste_prompt = command.paste_prompt.clone();
        let asked = prompt.map(|(text, sender)| (text.to_string(), sender.clone()));
        let runtime = tokio::runtime::Handle::current();
        // The rest can't be cancelled half way: a process that started is
        // always registered, or ended.
        let session = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let sessions = &ticket.sessions;
            let last_prompt = history::last_prompt(sessions, &*host, &ticket.id);
            let first_prompt = history::first_prompt(sessions, &*host, &ticket.id);
            sessions.learn_home(&*host, &ticket.id);
            let begin = Begin {
                workspace_id,
                command,
                pty_id,
                hooks,
                asked,
                last_prompt,
                first_prompt,
                runtime,
                scribe: scribe.clone(),
            };
            let (id, sessions) = (ticket.id.clone(), ticket.sessions.clone());
            let began = ticket.begin(begin, first);
            if began.is_err() {
                sessions.chats.end_run(&id, pty_id);
                sessions.usage_ended(pty_id);
                host.not_started(&id);
            } else if let Some(scribe) = scribe {
                sessions.write_down(&id, scribe, notes);
            }
            began
        })
        .await
        .map_err(|e| format!("Failed to start Claude: {e}"))??;
        self.touched(id);
        Ok((session, paste_prompt))
    }

    fn write_down(&self, id: &str, scribe: Arc<Scribe>, notes: Arc<HookNotes>) {
        lock(&self.scribes).insert(id.to_string(), scribe.clone());
        let (me, id) = (self.me.clone(), id.to_string());
        let Some(runtime) = self.runtime() else {
            return;
        };
        runtime.spawn(async move {
            scribe.clone().follow(notes).await;
            if let Some(sessions) = me.upgrade() {
                let mut all = lock(&sessions.scribes);
                if all
                    .get(&id)
                    .is_some_and(|other| Arc::ptr_eq(other, &scribe))
                {
                    all.remove(&id);
                }
            }
        });
    }

    /// Returns once nothing more comes from a process that is gone.
    pub(super) async fn is_written_down(&self, id: &str) {
        let scribe = lock(&self.scribes).get(id).cloned();
        if let Some(scribe) = scribe {
            scribe.done().await;
        }
    }

    pub fn leave(&self, id: &str, viewer_id: &str) {
        if self.hub.leave(id, viewer_id, Moment::now()) {
            self.touched(id);
        }
    }

    /// The viewer's window or connection is gone. Sessions keep running.
    pub fn viewer_left(&self, viewer_id: &str) {
        let was_in = self.sessions_of(viewer_id);
        self.chats.viewer_left(viewer_id);
        for id in self.hub.viewer_left(viewer_id, Moment::now()) {
            self.touched(&id);
        }
        self.left_team(viewer_id, was_in);
    }

    /// Type into a session. Only someone who has it open can.
    pub async fn write(&self, id: &str, viewer_id: &str, data: &[u8]) -> Result<(), String> {
        let running = self.running(id).ok_or(NOT_FOUND)?;
        let _input = running.input.lock().await;
        if !self.hub.has_open(id, viewer_id) {
            return Err(NOT_FOUND.to_string());
        }
        let is_local = viewer_id == LOCAL_VIEWER;
        if !is_only_answers(data) && !self.may_decide(id, is_local) {
            return Err(HOST_DECIDES.to_string());
        }
        running.signs.typed(data);
        let changed = self.hub.input(id, viewer_id, data, Moment::now())?;
        running.pty.write(data).await?;
        if changed {
            self.touched(id);
        }
        Ok(())
    }

    pub fn resize(&self, id: &str, viewer_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        if self.hub.resize(id, viewer_id, cols, rows, Moment::now())? {
            self.touched(id);
        }
        Ok(())
    }

    /// End a session for everyone, because the app has to. Returns when the
    /// process is gone.
    pub async fn stop(&self, id: &str) {
        self.stop_for(id, None).await;
    }

    /// `by` ends a session for everyone.
    pub async fn stop_by(&self, id: &str, by: Viewer) {
        if self.get(id).is_some() {
            self.did(id, "session_stopped", "", Some(&by));
        }
        self.stop_for(id, Some(by)).await;
    }

    async fn stop_for(&self, id: &str, by: Option<Viewer>) {
        self.stop_where(
            by,
            |starting_id, starting| starting.stopped |= starting_id == id,
            |live_id, _| live_id == id,
        )
        .await;
    }

    pub async fn stop_workspace(&self, workspace_id: &str) {
        self.stop_where(
            None,
            |_, starting| starting.stopped_workspaces.push(workspace_id.to_string()),
            |_, of| of == workspace_id,
        )
        .await;
    }

    pub async fn stop_all(&self) {
        let mark = |_: &str, starting: &mut Starting| starting.stopped = true;
        self.stop_where(None, mark, |_, _| true).await;
        self.keep_choices();
        self.keep_activity().await;
        self.keep_usage().await;
    }

    async fn stop_where(
        &self,
        by: Option<Viewer>,
        mark: impl Fn(&str, &mut Starting),
        matches: impl Fn(&str, &str) -> bool,
    ) {
        let found: Vec<Arc<Running>> = {
            let mut processes = lock(&self.processes);
            for (id, starting) in &mut processes.starting {
                mark(id, starting);
            }
            let live = processes.live.iter();
            live.filter(|(id, running)| matches(id, &running.workspace_id))
                .map(|(id, running)| {
                    self.hub.stopping(id, running.pty_id, by.clone());
                    running.clone()
                })
                .collect()
        };
        let mut stops = tokio::task::JoinSet::new();
        for running in found {
            stops.spawn(async move {
                running.end().await;
                if let Some(scribe) = &running.scribe {
                    scribe.done().await;
                }
            });
        }
        while stops.join_next().await.is_some() {}
        // One may have gone to rest meanwhile.
        let is_it = |live: &LiveSession| matches(&live.chat_session_id, &live.workspace_id);
        for ended in self.hub.end_rest(by.as_ref(), is_it, Moment::now()) {
            let _order = lock(&self.emitting);
            if let Some(host) = self.host() {
                host.changed(&ended);
            }
        }
    }

    pub(super) fn has_processes(&self) -> bool {
        !lock(&self.processes).live.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<LiveSession> {
        self.hub.get(id)
    }

    pub fn list(&self) -> Vec<LiveSession> {
        self.hub.list()
    }

    pub(super) fn running(&self, id: &str) -> Option<Arc<Running>> {
        lock(&self.processes).live.get(id).cloned()
    }

    /// Something about the session changed: fit its terminal and tell the
    /// host.
    pub(super) fn touched(&self, id: &str) {
        if let Some(running) = self.running(id) {
            running
                .pty
                .resize(|| self.hub.get(id).map(|s| (s.cols, s.rows)));
            running.signs.used(Moment::now());
            self.looks.touched(id);
        }
        self.wake.notify_one();
        self.team_changed();
        let _order = lock(&self.emitting);
        // Read under the lock: the last call carries the newest state.
        if let (Some(host), Some(session)) = (self.host(), self.hub.get(id)) {
            self.present(id, &session.viewers);
            host.changed(&session);
        }
    }

    fn output(&self, id: &str, pty_id: u64, bytes: &[u8]) {
        if self.hub.output(id, pty_id, bytes, Moment::now()) {
            self.touched(id);
        } else {
            self.wake.notify_one();
        }
    }

    /// What a hook of the process `pty_id` said, whichever way it came.
    /// Returns the transcript if this is a new one.
    pub(super) fn noted(
        &self,
        id: &str,
        pty_id: u64,
        event: &HookEvent,
        now: Moment,
    ) -> (Option<chat::Transcript>, Option<String>) {
        let running = self.running(id).filter(|running| running.pty_id == pty_id);
        if let (Some(running), Some(claude_id)) = (running, &event.claude_session_id) {
            running.signs.talks_in(claude_id);
        }
        let waits = self.heard(id, pty_id, event, now);
        if self.hub.hook(id, pty_id, event, now) || waits {
            self.touched(id);
        }
        let decided = self.hub.decisions(id, |known| known.hook(event, now));
        let decided = decided.unwrap_or_default();
        let by_whom = by_whom::decided(&decided).filter(|_| self.is_shared(id));
        self.decided(id, decided);
        let transcript = self.chats.hook(id, pty_id, event);
        if self.hub.other_agent(id).is_none() {
            self.usage_heard(id, pty_id, event);
        }
        (transcript, by_whom)
    }

    /// The process of `id` is gone.
    fn ended(&self, id: &str, pty_id: u64, code: Option<i32>, runtime: &tokio::runtime::Handle) {
        let running = {
            let mut processes = lock(&self.processes);
            let ours = processes.live.get(id).is_some_and(|r| r.pty_id == pty_id);
            ours.then(|| processes.live.remove(id)).flatten()
        };
        if let Some(running) = &running {
            self.fork_begun(id);
            if let Some(scribe) = &running.scribe {
                scribe.end();
            }
        }
        self.chats.end_run(id, pty_id);
        self.usage_ended(pty_id);
        self.looks.ended(id);
        if let Some(ended) = self.hub.end(id, pty_id, code, Moment::now()) {
            for (out, missed) in ended.undelivered {
                // This thread has no timer of its own.
                runtime.spawn(async move {
                    let _ = tokio::time::timeout(LAST_WORDS_WAIT, deliver(out, missed)).await;
                });
            }
            let _order = lock(&self.emitting);
            self.present(id, &[]);
            if let Some(host) = self.host() {
                if !ended.session.resting {
                    host.changed(&ended.session);
                }
                // It rests, or someone may have started it again already.
                if let Some(session) = self.hub.get(id) {
                    host.changed(&session);
                }
            }
        }
        self.team_changed();
        if let Some(running) = running {
            running.pty.close();
            running.ended.send_replace(true);
        }
    }

    /// One task lets time pass for all sessions. It sleeps while nothing can
    /// change by itself.
    fn start_ticker(self: &Arc<Self>) {
        if self.ticking.swap(true, Ordering::Relaxed) {
            return;
        }
        let sessions = Arc::downgrade(self);
        let wake = self.wake.clone();
        self.watch_idle();
        tokio::spawn(async move {
            loop {
                let Some(pause) = sessions.upgrade().map(|s| s.hub.next_tick()) else {
                    return;
                };
                match pause {
                    Some(pause) => tokio::time::sleep(pause).await,
                    None => wake.notified().await,
                }
                let Some(sessions) = sessions.upgrade() else {
                    return;
                };
                let now = Moment::now();
                for id in sessions.hub.tick(now) {
                    sessions.touched(&id);
                }
                sessions.close_left_open(now.at);
            }
        });
    }
}

impl Drop for ClaudeSessions {
    fn drop(&mut self) {
        // Let the ticker see that it is over.
        self.wake.notify_one();
        self.looks.over();
    }
}

async fn deliver(out: OutSink, messages: Vec<PtyOut>) {
    for message in messages {
        if out.send(message).await.is_err() {
            return;
        }
    }
}

/// Marks a session as starting, so that a stop reaches it.
struct StartTicket {
    sessions: Arc<ClaudeSessions>,
    id: String,
}

struct Begin {
    workspace_id: String,
    command: NativeCommand,
    pty_id: u64,
    hooks: Option<McpBridgeSession>,
    asked: Option<(String, Viewer)>,
    last_prompt: Option<LastPrompt>,
    first_prompt: Option<LastPrompt>,
    runtime: tokio::runtime::Handle,
    scribe: Option<Arc<Scribe>>,
}

impl StartTicket {
    fn new(sessions: Arc<ClaudeSessions>, id: &str) -> Self {
        lock(&sessions.processes)
            .starting
            .insert(id.to_string(), Starting::default());
        Self {
            sessions,
            id: id.to_string(),
        }
    }

    fn check(&self, processes: &Processes, workspace_id: &str) -> Result<(), String> {
        let stopped = processes.starting.get(&self.id).is_none_or(|starting| {
            starting.stopped
                || starting
                    .stopped_workspaces
                    .iter()
                    .any(|w| w == workspace_id)
        });
        if stopped {
            return Err("The session was stopped while Claude was starting".to_string());
        }
        Ok(())
    }

    /// Start the process and register it with its first viewer.
    fn begin(self, begin: Begin, first: Option<Joining>) -> Result<LiveSession, String> {
        let sessions = &self.sessions;
        let id = self.id.as_str();
        let pty_id = begin.pty_id;
        self.check(&lock(&sessions.processes), &begin.workspace_id)?;
        // Sharing may have ended while the command was prepared.
        let sender = begin.asked.as_ref().map(|(_, sender)| sender.clone());
        let may_ask = || sender.as_ref().is_none_or(|s| sessions.may_send(id, s));
        let may_join = first
            .as_ref()
            .is_none_or(|joining| sessions.may_send(id, &joining.viewer));
        if !may_ask() || !may_join {
            return Err(NOT_FOUND.to_string());
        }
        let size = first.as_ref().and_then(|joining| joining.size);
        let size = size.map_or(UNSEEN_SIZE, hub::usable);
        let mut extra_env: Vec<(&str, OsString)> = Vec::new();
        if let Some(hooks) = &begin.hooks {
            let handle = hooks.handle();
            extra_env.push((hook::ENV_ADDR, handle.socket_addr.clone().into()));
            extra_env.push((hook::ENV_AUTH, handle.hook_token.clone().into()));
        }
        let weak = Arc::downgrade(sessions);
        let chat_env = sessions.chats.begin_run(weak, id, pty_id, &begin.command);
        // The figures are Claude's.
        if begin.command.other.is_none() {
            sessions.usage_began(id, pty_id, &begin.command.cwd);
        }
        extra_env.extend(chat_env);
        let pty::Spawned {
            pty,
            output,
            mut child,
        } = pty::spawn(&begin.command, &extra_env, size)?;
        let written = pty.written.clone();
        let session = {
            let mut processes = lock(&sessions.processes);
            // It may have started with the prompt of somebody who is out now.
            let allowed = self
                .check(&processes, &begin.workspace_id)
                .and_then(|()| may_ask().then_some(()).ok_or_else(|| NOT_FOUND.into()));
            if let Err(e) = allowed {
                drop(processes);
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
            let now = Moment::now();
            let started = Started {
                workspace_id: begin.workspace_id.clone(),
                pty_id,
                size,
                asked: begin.asked,
                // The others call theirs at the first prompt only.
                expects_hooks: begin.hooks.is_some()
                    && begin.scribe.is_none()
                    && hook::is_in(&begin.command.args),
                signs_in: begin.command.signs_in,
                on_saved_key: claude_sign_in::helper::is_in(&begin.command.args),
                permission_mode: begin.command.permission_mode,
                last_prompt: begin.last_prompt,
                first_prompt: begin.first_prompt,
                agent: begin
                    .command
                    .other
                    .as_ref()
                    .map_or(SessionAgent::Claude, |o| o.agent),
            };
            sessions.hub.insert(id, started, now);
            if let Some(joining) = first {
                // Fails only when sharing just ended; the session stays.
                let _ = sessions.hub.join(id, joining, now);
            }
            let cwd = begin.command.cwd.to_string_lossy();
            let running = Running {
                pty_id,
                pty,
                turn: tokio::sync::Mutex::new(()),
                input: tokio::sync::Mutex::new(()),
                left_behind: Mutex::default(),
                again: Mutex::default(),
                signs: Signs::of(&begin.command, now),
                folder: crate::path::strip_verbatim_prefix(&cwd).to_string(),
                workspace_id: begin.workspace_id,
                scribe: begin.scribe,
                ended: watch::Sender::new(false),
                _hooks: begin.hooks,
            };
            processes.live.insert(id.to_string(), Arc::new(running));
            sessions.hub.get(id).ok_or("Claude did not start")?
        };

        let (output_end, ending) = super::waiter::ending();
        let reader = (sessions.clone(), self.id.clone());
        let pace = (sessions.clone(), self.id.clone());
        let reading = spawn_paced_reader(
            output,
            move || pace.0.hub.pace(&pace.1, written.elapsed()),
            move |bytes| reader.0.output(&reader.1, pty_id, &bytes),
            move || drop(output_end),
        );
        let waiter = (sessions.clone(), self.id.clone());
        let runtime = begin.runtime.clone();
        let waiting = ending.wait(child, move |code| {
            waiter.0.ended(&waiter.1, pty_id, code, &runtime);
        });
        if let Err(e) = reading.and(waiting) {
            let running = sessions.running(id);
            sessions.ended(id, pty_id, None, &begin.runtime);
            if let Some(running) = running {
                // Nothing waits for this process, so end it by force too.
                begin.runtime.spawn(async move {
                    running.kill().await;
                    if let Some(pid) = running.pty.pid {
                        let _ = crate::agent::stop_agent(pid).await;
                    }
                });
            }
            return Err(format!("Failed to start the terminal: {e}"));
        }
        Ok(session)
    }
}

impl Drop for StartTicket {
    fn drop(&mut self) {
        lock(&self.sessions.processes).starting.remove(&self.id);
    }
}

/// Receives the hook notes of one process.
pub(super) struct HookNotes {
    sessions: Weak<ClaudeSessions>,
    id: String,
    pty_id: u64,
    prompts: tokio::sync::mpsc::UnboundedSender<Prompt>,
    /// Set when this is not Claude.
    scribe: Option<Arc<Scribe>>,
}

impl HookNotes {
    pub(super) fn sessions(&self) -> &Weak<ClaudeSessions> {
        &self.sessions
    }

    async fn heard(self: &Arc<Self>, payload: BridgePayload) -> BridgeResponse {
        let BridgePayload::HookEvent { input } = payload else {
            return BridgeResponse::err("not a session hook");
        };
        let Ok(event) = serde_json::from_value::<HookEvent>(input) else {
            return BridgeResponse::err("unreadable hook");
        };
        match &self.scribe {
            Some(scribe) => scribe.hook(event, self).await,
            None => self.note(event).await,
        }
    }

    pub(super) async fn note_all(&self, events: Vec<HookEvent>) {
        for event in events {
            self.note(event).await;
        }
    }

    /// What Claude's hooks say, or a scribe in their place.
    pub(super) async fn note(&self, event: HookEvent) -> BridgeResponse {
        let Some(sessions) = self.sessions.upgrade() else {
            return BridgeResponse::err("no session");
        };
        let (hub, now) = (&sessions.hub, Moment::now());
        let (transcript, mut by_whom) = sessions.noted(&self.id, self.pty_id, &event, now);
        let name = event.event.clone();
        let answer = |by_whom: Option<String>| BridgeResponse {
            data: by_whom.and_then(|text| context_for(SessionAgent::Claude, &name, &text)),
            ..BridgeResponse::message("ok")
        };
        if let Some(prompt) = event.prompt.filter(|_| !event.subagent) {
            let prompt = history::clean_prompt(&prompt);
            if history::is_from_a_person(&prompt) {
                let mut prompt = hub.prompt(&self.id, self.pty_id, prompt, now);
                if let Some(sender) = &prompt.sender {
                    sessions.chats.came_from(&self.id, &prompt.text, sender);
                }
                let is_shared = sessions.is_shared(&self.id);
                by_whom = is_shared.then(|| by_whom::sent(&prompt));
                if sessions.is_told_again(&self.id, self.pty_id, &prompt.text) {
                    return answer(by_whom);
                }
                prompt.prompt_id = event.prompt_id;
                prompt.text = sessions.tags_for_people(prompt.text);
                let by = By::Person(prompt.sender.as_ref());
                let of = prompt.prompt_id.clone();
                if sessions.mentions(&self.id, self.pty_id, &prompt.text, by, of, now) {
                    sessions.touched(&self.id);
                }
                let _ = self.prompts.send(prompt);
            }
        }
        if event.event == "Stop"
            && !event.subagent
            && let Some(path) = sessions.chats.path(&self.id)
        {
            let naming = chat::use_title(self.sessions.clone(), self.id.clone(), path);
            tokio::spawn(naming);
        }
        if event.event == "Interrupt"
            && !event.subagent
            && let Some(running) = sessions.running(&self.id)
            && running.pty_id == self.pty_id
        {
            lock(&running.left_behind).stopped();
        }
        if !event.subagent && matches!(event.event.as_str(), "Stop" | "StopFailure" | "Interrupt") {
            let (sessions, id) = (sessions.clone(), self.id.clone());
            tokio::task::spawn_blocking(move || sessions.fork_begun(&id));
        }
        if event.event == "SessionStart"
            && !event.subagent
            && let Some(claude_id) = event.claude_session_id
            && !sessions
                .chats
                .is_empty_fork(&self.id, self.pty_id, &claude_id)
            && let Some(host) = sessions.host()
        {
            let id = self.id.clone();
            let saved = tokio::task::spawn_blocking(move || {
                let before = host.open_db().ok().and_then(|db| {
                    let session = db.get_chat_session(&id).ok()??;
                    Some(session.session_id)
                });
                host.claude_session_id(&id, &claude_id);
                if let Some(transcript) = transcript
                    && transcript.resolve().is_ok()
                    && let Ok(db) = host.open_db()
                {
                    // Without it the path is worked out again.
                    let path = transcript.path().to_string_lossy();
                    let _ = db.save_claude_transcript(&id, &claude_id, &path);
                    if before.is_some_and(|before| before.as_ref() != Some(&claude_id)) {
                        chat::name_resumed(&*host, &id, &transcript);
                    }
                }
            });
            // A folder that doesn't answer must not hold up Claude.
            let _ = tokio::time::timeout(SAVE_WAIT, saved).await;
        }
        answer(by_whom)
    }

    /// Who sent `prompt` to an agent that will report it once more. `None` in
    /// a session that is not shared.
    pub(super) fn who_sent(&self, prompt: &str) -> Option<String> {
        let sessions = self.sessions.upgrade()?;
        let hub = sessions.is_shared(&self.id).then_some(&sessions.hub)?;
        let prompt = hub.prompt_ahead(&self.id, self.pty_id, prompt.into(), Moment::now());
        Some(by_whom::sent(&prompt))
    }
}

impl Sink for Arc<HookNotes> {
    fn handle(
        &self,
        payload: BridgePayload,
    ) -> Pin<Box<dyn Future<Output = BridgeResponse> + Send + '_>> {
        Box::pin(self.heard(payload))
    }
}

#[cfg(all(test, unix))]
#[path = "manager_tests.rs"]
mod tests;
