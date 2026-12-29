//! What the chat of each session knows, and who watches it.
//!
//! Two locks per chat, always taken in this order: the view, held while the
//! transcript is read, and the state, held for a moment only.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::Utf8Bytes;

use super::super::hook::{self, HookEvent};
use super::super::launch;
use super::super::lead;
use super::super::manager::ClaudeSessions;
use super::super::mode;
use super::super::{ClaudeHost, Moment, NOT_FOUND, NativeCommand, OutSink};
use super::ask::Asks;
use super::background::{Told, workspace_of};
use super::coming::AllComing;
use super::context::{ContextUse, Limits};
use super::follow::Follower;
use super::http::{self, Pass, Receiver, Reply};
use super::lines::complete_end;
use super::live::Live;
use super::place::{Folder, Shown, Transcript};
use super::rewound::Rewound;
use super::text::short;
use super::{ChatEntry, ChatEvent, Current, Limit, place};

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The chats of all sessions that run or are watched.
#[derive(Default)]
pub struct Chats(
    Mutex<HashMap<String, Arc<Chat>>>,
    /// Openings that were left, newest last: the open may still come.
    Mutex<VecDeque<Left>>,
    Mutex<Limits>,
);

/// Session, viewer and opening.
type Left = (String, String, String);
const MAX_LEFT: usize = 256;

pub(super) struct Chat {
    pub id: String,
    /// While somebody watches.
    pub view: Mutex<Option<View>>,
    pub state: Mutex<State>,
    pub wake: Notify,
    /// Whoever sends to the session holds it, one after the other.
    pub line: tokio::sync::Mutex<()>,
}

#[derive(Default)]
pub(super) struct State {
    pub run: Option<Run>,
    pub subs: Vec<Sub>,
    pub coming: AllComing,
    /// A task sends to `subs`.
    pub pumping: bool,
    pub last_epoch: u64,
    /// When the last process here ended.
    pub ended_ms: i64,
}

/// A conversation that runs in another terminal goes on writing. One that
/// doesn't for so long has ended, or its tool takes very long.
const WRITES_WITHIN: Duration = Duration::from_secs(15 * 60);

impl Chat {
    /// The transcript that the process here named, or that of its original for
    /// a fork without one. May block.
    pub(super) fn named(&self) -> Option<Shown> {
        let (path, past) = {
            let state = lock(&self.state);
            let run = state.run.as_ref()?;
            let past = run.fork.as_ref().and_then(|fork| fork.past.clone());
            (run.own_path(), past)
        };
        match past {
            Some(past) if !path.as_ref().is_some_and(Transcript::is_there) => Some(past),
            _ => path.map(|path| self.without_rewound(path)),
        }
    }

    /// The transcript to read. May block.
    pub(super) fn shown(&self, host: &dyn ClaudeHost) -> Result<Option<Shown>, String> {
        if let Some(named) = self.named() {
            return Ok(Some(named));
        }
        let run = |state: &State| state.run.as_ref()?.config_dir.clone();
        let config_dir = run(&lock(&self.state));
        let saved = place::saved(host, &self.id, config_dir)?;
        Ok(saved.map(Shown::from))
    }

    /// When the process began that runs now.
    pub(super) fn runs_since_ms(&self) -> Option<i64> {
        lock(&self.state).run.as_ref().map(|run| run.since_ms)
    }

    /// What Claude said last about its background tasks. `None` without a
    /// process here, and when it is too old to say it.
    pub(super) fn told_running(&self) -> Option<Told> {
        lock(&self.state).run.as_ref()?.told.clone()
    }

    /// No tool that began before can still run. Without a process here, the
    /// conversation in `path` may still run in another terminal. May block.
    pub(super) fn alive_since_ms(&self, path: Option<&Transcript>) -> i64 {
        let ended_ms = {
            let state = lock(&self.state);
            match &state.run {
                Some(run) => return run.since_ms,
                None => state.ended_ms,
            }
        };
        let written = path.and_then(Transcript::written);
        // One in the future was written just now.
        let is_recent = |at: SystemTime| at.elapsed().map_or(true, |ago| ago < WRITES_WITHIN);
        match written.is_some_and(is_recent) {
            true => ended_ms,
            false => i64::MAX,
        }
    }
}

/// One process.
pub(super) struct Run {
    pub pty_id: u64,
    pub since_ms: i64,
    pub config_dir: Option<PathBuf>,
    pub folder: Folder,
    /// The transcript, once a hook has named it.
    pub path: Option<Transcript>,
    /// Until it has a transcript of its own.
    pub fork: Option<Fork>,
    /// Until the conversation goes on from there.
    pub rewound: Option<Rewound>,
    pub started: bool,
    pub live: Live,
    pub asks: Asks,
    /// From hooks, and when.
    pub model: Option<(i64, String)>,
    pub effort: Option<(i64, String)>,
    /// The last one that Claude named.
    pub mode: Option<&'static str>,
    /// What it had running in the background at the end of its last turn.
    told: Option<Told>,
    /// What a lead has.
    pub tool: Option<Arc<lead::ToolSeen>>,
    _passes: [Option<Pass>; 2],
}

/// A process that goes on from the conversation of another session. Claude
/// writes nothing before the first message.
pub(super) struct Fork {
    /// Claude's id for the new conversation.
    claude_id: String,
    /// The conversation as it was then.
    past: Option<Shown>,
}

impl Fork {
    /// `None` when `command` starts no fork. May block.
    fn of(host: &dyn ClaudeHost, id: &str, command: &NativeCommand) -> Option<Self> {
        let claude_id = launch::fork_id(&command.args)?;
        let past = place::saved(host, id, place::config_dir_of(command));
        let past = past.ok().flatten().and_then(|path| {
            let until = complete_end(&path.open().ok()??).ok()?;
            let until = Some(until);
            Some(Shown { path, until })
        });
        Some(Self { claude_id, past })
    }
}

pub(super) struct Sub {
    pub viewer_id: String,
    pub is_local: bool,
    pub opening: Option<String>,
    /// See [`super::Opening`].
    pub only_added: bool,
    pub out: OutSink,
    pub open: Arc<AtomicBool>,
    /// It missed something and has not been told.
    pub behind: bool,
}

/// What subscribers have seen.
pub(super) struct View {
    pub follower: Option<Follower>,
    pub epoch: u64,
    pub seq: u64,
    pub sent: Option<Current>,
    pub sent_at: std::time::Instant,
    /// Prompts whose sender may be stored in a moment, and since when.
    pub unnamed: Vec<(ChatEntry, std::time::Instant)>,
    pub looked_up: std::time::Instant,
}

/// An event on its way to one subscriber.
#[derive(Clone)]
pub struct ChatOut {
    pub(super) event: Arc<ChatEvent>,
    pub(super) open: Arc<AtomicBool>,
}

impl ChatOut {
    /// `None` when the subscription ended while it waited to be sent.
    pub fn event(&self) -> Option<&ChatEvent> {
        self.open.load(Ordering::SeqCst).then_some(&*self.event)
    }

    /// As [`Self::event`]: the message for a paired machine. It is packed once
    /// for all who read along.
    pub fn message(&self) -> Option<Utf8Bytes> {
        let event = self.event()?;
        let pack = || {
            let message = event.as_message();
            serde_json::to_string(&message).unwrap_or_default().into()
        };
        Some(event.message.get_or_init(pack).clone())
    }
}

#[derive(Serialize)]
struct Message<'a> {
    event: &'static str,
    payload: &'a ChatEvent,
}

impl ChatEvent {
    fn as_message(&self) -> Message<'_> {
        Message {
            event: super::CHAT_EVENT,
            payload: self,
        }
    }

    /// It names a session that paired machines may not know of, so their
    /// message is another one.
    pub(super) fn pack_without_names(&self, sessions: &ClaudeSessions) {
        let mut message = serde_json::to_value(self.as_message()).unwrap_or_default();
        sessions.hide_names(&mut message);
        let _ = self.message.set(message.to_string().into());
    }
}

/// Without a word of the conversation: this may end up in a log.
impl std::fmt::Debug for ChatOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ChatOut({})", self.event.seq)
    }
}

impl Drop for Sub {
    fn drop(&mut self) {
        self.open.store(false, Ordering::SeqCst);
    }
}

impl Chats {
    pub(super) fn get(&self, id: &str) -> Option<Arc<Chat>> {
        lock(&self.0).get(id).cloned()
    }

    /// May block, see [`Limits`].
    pub(super) fn load_limits(&self, host: &dyn ClaudeHost) {
        lock(&self.2).load(host);
    }

    pub(super) fn save_limits(&self, host: &dyn ClaudeHost) {
        lock(&self.2).save(host);
    }

    /// How full the conversation is that `follower` reads, with `model`.
    pub(super) fn context(&self, follower: &Follower, model: Option<&str>) -> ContextUse {
        let told = follower.told.as_ref();
        let report = follower.report.clone();
        ContextUse {
            used: follower.used.filter(|used| *used > 0),
            limit: lock(&self.2).of(follower.path().folder(), model, told),
            reported_at_ms: report.as_ref().map(|report| report.at_ms),
            report,
        }
    }

    /// Whether the last answer in a session was that the usage limit is
    /// reached. May block.
    pub(in super::super) fn limit(
        &self,
        host: &dyn ClaudeHost,
        id: &str,
    ) -> Result<Option<Limit>, String> {
        let Some(shown) = self.of(id).shown(host)? else {
            return Ok(None);
        };
        let (follower, _) = Follower::start(shown, 1).map_err(|e| e.to_string())?;
        Ok(follower.limit)
    }

    pub(super) fn left_early(&self, id: &str, viewer_id: &str, opening: &str) {
        let mut left = lock(&self.1);
        if left.len() >= MAX_LEFT {
            left.pop_front();
        }
        left.push_back((id.into(), viewer_id.into(), opening.into()));
    }

    pub(super) fn has_left(&self, id: &str, viewer_id: &str, opening: &str) -> bool {
        let left = lock(&self.1);
        left.iter()
            .any(|(i, v, o)| i == id && v == viewer_id && o == opening)
    }

    /// The folder a session works in, and Claude's config folder for it. May
    /// block.
    pub(in super::super) fn folders(
        &self,
        host: &dyn ClaudeHost,
        id: &str,
    ) -> Result<(PathBuf, PathBuf), String> {
        let db = host.open_db()?;
        let workspace = workspace_of(&db, id)?.ok_or(NOT_FOUND)?;
        let chat = self.of(id);
        let running = lock(&chat.state)
            .run
            .as_ref()
            .and_then(|run| run.config_dir.clone());
        let config = running.or_else(|| place::config_dir_in(&db, &workspace.id));
        let folder = workspace.worktree_path.map(PathBuf::from);
        folder.zip(config).ok_or_else(|| NOT_FOUND.to_string())
    }

    pub(super) fn of(&self, id: &str) -> Arc<Chat> {
        let mut chats = lock(&self.0);
        chats.retain(|_, chat| Arc::strong_count(chat) > 1 || chat.is_used());
        let new = || {
            Arc::new(Chat {
                id: id.to_string(),
                view: Mutex::default(),
                state: Mutex::default(),
                wake: Notify::new(),
                line: Default::default(),
            })
        };
        chats.entry(id.to_string()).or_insert_with(new).clone()
    }

    /// A process is about to start. Returns what its environment needs.
    pub(in super::super) fn begin_run(
        &self,
        sessions: Weak<ClaudeSessions>,
        id: &str,
        pty_id: u64,
        command: &NativeCommand,
    ) -> Vec<(&'static str, OsString)> {
        let chat = self.of(id);
        let host = sessions.upgrade().and_then(|sessions| sessions.host());
        let fork = host.and_then(|host| Fork::of(&*host, id, command));
        let other = command.other.as_deref();
        let lead = lead::pass_for(sessions.clone(), id, pty_id, &command.args);
        let (mut env, mut pass) = (Vec::new(), None);
        let no_list = place::no_plugin_list(command);
        let port = http::port().filter(|_| lead.is_some() || http::is_in(&command.args));
        if let Some(port) = port {
            // Neither token is for a proxy.
            env = place::no_proxy(command, port);
        }
        if http::is_in(&command.args) && port.is_some() {
            let hooks = Hooks {
                sessions,
                chat: Arc::downgrade(&chat),
                pty_id,
            };
            let new = Pass::new(http::PATH, Arc::new(hooks));
            env.push((http::ENV_AUTH, new.token.clone().into()));
            pass = Some(new);
        }
        let (lead, tool) = lead
            .map(|lead| {
                env.push(lead.env);
                (lead.pass, lead.seen)
            })
            .unzip();
        env.extend(no_list);
        let since_ms = Moment::now().ms as i64;
        lock(&chat.state).run = Some(Run {
            pty_id,
            since_ms,
            config_dir: match other {
                Some(other) => Some(other.config_dir.clone()),
                None => place::config_dir_of(command),
            },
            folder: Folder::new(&command.cwd),
            // No hook of another agent names the file that we write.
            path: other.and_then(|other| {
                Transcript::named(&other.record.to_string_lossy(), &other.config_dir)
            }),
            fork,
            rewound: None,
            started: false,
            live: Live::since(since_ms),
            asks: Asks::default(),
            model: None,
            effort: None,
            mode: None,
            told: None,
            tool,
            _passes: [pass, lead],
        });
        chat.wake.notify_one();
        env
    }

    /// `None` for a session that has no tool.
    pub(in super::super) fn tool_of(&self, id: &str) -> Option<Arc<lead::ToolSeen>> {
        lock(&self.get(id)?.state).run.as_ref()?.tool.clone()
    }

    pub(in super::super) fn end_run(&self, id: &str, pty_id: u64) {
        if let Some(chat) = self.get(id) {
            let mut state = lock(&chat.state);
            let run = state.run.take_if(|run| run.pty_id == pty_id);
            if run.is_some() {
                state.ended_ms = Moment::now().ms as i64;
            }
            drop(state);
            // Its token goes with it, and that takes another lock.
            drop(run);
            chat.wake.notify_one();
        }
        lock(&self.0).retain(|_, chat| Arc::strong_count(chat) > 1 || chat.is_used());
    }

    /// Something Claude's hooks said about the session itself. Returns the
    /// transcript if this is a new one.
    pub(in super::super) fn hook(
        &self,
        id: &str,
        pty_id: u64,
        event: &HookEvent,
    ) -> Option<Transcript> {
        let chat = self.get(id)?;
        let mut state = lock(&chat.state);
        let run = state.run.as_mut().filter(|run| run.pty_id == pty_id)?;
        let new = run.hook(event);
        chat.wake.notify_one();
        new
    }

    pub(in super::super) fn path(&self, id: &str) -> Option<Transcript> {
        let chat = self.get(id)?;
        let state = lock(&chat.state);
        state.run.as_ref()?.path.clone()
    }

    /// Where Claude keeps its things, and its id for the conversation, once a
    /// hook has named it.
    pub(in super::super) fn claude_of(&self, id: &str) -> Option<(PathBuf, Option<String>)> {
        let chat = self.get(id)?;
        let state = lock(&chat.state);
        let run = state.run.as_ref()?;
        let claude_id = run.path.as_ref().and_then(|path| path.path().file_stem());
        let claude_id = claude_id.map(|id| id.to_string_lossy().into_owned());
        Some((run.config_dir.clone()?, claude_id))
    }

    /// Claude began a conversation. True when it is a fork that has nothing
    /// of its own yet, so that nobody could go on from it.
    pub(in super::super) fn is_empty_fork(&self, id: &str, pty_id: u64, claude_id: &str) -> bool {
        let Some(chat) = self.get(id) else {
            return false;
        };
        let mut state = lock(&chat.state);
        let Some(run) = state.run.as_mut().filter(|run| run.pty_id == pty_id) else {
            return false;
        };
        // With another id it left the fork behind.
        run.fork = run.fork.take().filter(|fork| fork.claude_id == claude_id);
        run.fork.is_some()
    }

    /// The conversation of a fork that Claude has written now, with its id.
    /// Says so once. May block.
    pub(in super::super) fn fork_begun(&self, id: &str) -> Option<(String, Transcript)> {
        let chat = self.get(id)?;
        let path = {
            let state = lock(&chat.state);
            let run = state.run.as_ref()?;
            run.fork.as_ref()?;
            run.own_path()?
        };
        path.is_there().then_some(())?;
        let mut state = lock(&chat.state);
        let fork = state.run.as_mut()?.fork.take()?;
        Some((fork.claude_id, path))
    }

    pub(in super::super) fn viewer_left(&self, viewer_id: &str) {
        let chats: Vec<_> = lock(&self.0).values().cloned().collect();
        for chat in chats {
            chat.drop_subs(|sub| sub.viewer_id == viewer_id);
        }
    }

    /// The viewers of each chat that somebody reads.
    pub(in super::super) fn watchers(&self) -> Vec<(String, Vec<String>)> {
        let chats: Vec<_> = lock(&self.0).values().cloned().collect();
        let of = |chat: Arc<Chat>| {
            let state = lock(&chat.state);
            let viewers: Vec<_> = state.subs.iter().map(|sub| sub.viewer_id.clone()).collect();
            (!viewers.is_empty()).then(|| (chat.id.clone(), viewers))
        };
        chats.into_iter().filter_map(of).collect()
    }

    pub(in super::super) fn is_watched_by(&self, id: &str, viewer_id: &str) -> bool {
        let Some(chat) = self.get(id) else {
            return false;
        };
        let state = lock(&chat.state);
        state.subs.iter().any(|sub| sub.viewer_id == viewer_id)
    }

    /// Somebody has its chat open.
    pub(in super::super) fn is_watched(&self, id: &str) -> bool {
        self.get(id).is_some_and(|chat| lock(&chat.view).is_some())
    }

    #[cfg(test)]
    pub(in super::super) fn started(&self, sessions: &ClaudeSessions, id: &str) -> bool {
        self.get(id).is_some_and(|chat| chat.takes_input(sessions))
    }

    /// Other machines are out at once.
    pub(in super::super) fn unshared(&self, id: &str) {
        if let Some(chat) = self.get(id) {
            chat.drop_subs(|sub| !sub.is_local);
        }
    }
}

impl Chat {
    fn is_used(&self) -> bool {
        let state = lock(&self.state);
        state.run.is_some() || !state.subs.is_empty() || state.pumping
    }

    pub(super) fn drop_subs(&self, gone: impl Fn(&Sub) -> bool) {
        lock(&self.state).subs.retain(|sub| !gone(sub));
        self.wake.notify_one();
    }
}

impl Run {
    /// The transcript, also when no hook can name it.
    fn own_path(&self) -> Option<Transcript> {
        self.path.clone().or_else(|| {
            let fork = self.fork.as_ref()?;
            Some(fork.past.as_ref()?.path.next_to(&fork.claude_id))
        })
    }

    fn hook(&mut self, event: &HookEvent) -> Option<Transcript> {
        if let Some(call) = event.call.as_ref()
            && event.event != "PermissionRequest"
        {
            self.asks.end(|ask| ask.is_about(call));
        }
        if event.subagent {
            return None;
        }
        let now = Moment::now().ms as i64;
        let newer = |new: &Option<String>, old: &mut Option<(i64, String)>| {
            let new = new.as_deref().map(|name| (now, short(name)));
            new.or(old.take())
        };
        self.model = newer(&event.model, &mut self.model);
        self.effort = newer(&event.effort, &mut self.effort);
        let named = event.permission_mode.as_deref();
        self.mode = named.and_then(mode::known).or(self.mode);
        if let Some(ids) = &event.running {
            self.told = Some(Told {
                at_ms: Moment::now().ms as i64,
                ids: ids.clone(),
            });
        }
        match event.event.as_str() {
            "Stop" | "StopFailure" => {
                self.asks.end_all(|ask| !ask.subagent);
                self.live.turn_over();
            }
            "Interrupt" => {
                self.asks.end_all(|_| true);
                self.live.turn_over();
            }
            "SessionEnd" => {
                self.asks.end_all(|_| true);
                self.live.clear();
            }
            "UserPromptSubmit" => self.live.next_turn(),
            _ => {}
        }
        // The others may come before its first questions are answered.
        self.started |= !matches!(
            event.event.as_str(),
            "SessionStart" | "SessionEnd" | "Notification"
        );
        if event.event == "SessionEnd" {
            return None;
        }
        let path = Transcript::named(
            event.transcript_path.as_deref()?,
            self.config_dir.as_deref()?,
        )?;
        if self.path.as_ref() == Some(&path) {
            return None;
        }
        self.path = Some(path.clone());
        Some(path)
    }
}

/// Receives the HTTP hooks of one process.
struct Hooks {
    sessions: Weak<ClaudeSessions>,
    chat: Weak<Chat>,
    pty_id: u64,
}

impl Receiver for Hooks {
    fn receive(&self, note: Value) -> Reply {
        let Some(chat) = self.chat.upgrade() else {
            return Reply::Now;
        };
        if let Some("PostToolUse" | "PostToolUseFailure") = note["hook_event_name"].as_str() {
            let has_a_process = note["tool_name"].as_str().is_none_or(hook::has_a_process);
            if let (false, Some(sessions)) = (has_a_process, self.sessions.upgrade())
                && let Some(event) = hook::read_note(&note)
            {
                sessions.noted(&chat.id, self.pty_id, &event, Moment::now());
            }
            let asks_who = note["tool_name"] == "ListAgents";
            let sessions = self.sessions.upgrade().filter(|_| asks_who);
            let resting = sessions.and_then(|sessions| sessions.who_rests(&chat.id));
            return resting.map_or(Reply::Now, Reply::With);
        }
        if note["hook_event_name"] == "PreToolUse" {
            let sessions = self.sessions.upgrade();
            let answer = sessions.and_then(|sessions| sessions.wakes(&note["tool_input"]));
            let gone = Box::new(|| {});
            return answer.map_or(Reply::Now, |answer| Reply::Later { answer, gone });
        }
        // What a person allows "for this session" only this process knows.
        if note["hook_event_name"] == "PermissionRequest"
            && !matches!(
                note["tool_name"].as_str(),
                Some("AskUserQuestion" | "ExitPlanMode")
            )
            && let Some(sessions) = self.sessions.upgrade()
            && let Some(running) = sessions.running(&chat.id)
        {
            running.signs.only_here();
        }
        let now_ms = Moment::now().ms as i64;
        let mut state = lock(&chat.state);
        let run = state.run.as_mut().filter(|run| run.pty_id == self.pty_id);
        let Some(run) = run else {
            return Reply::Now;
        };
        let subagent = note["agent_id"].as_str().is_some_and(|id| !id.is_empty());
        let reply = match note["hook_event_name"].as_str() {
            Some("MessageDisplay") if !subagent => {
                if let Some(took) = run.live.add(&note, now_ms) {
                    tracing::info!(
                        target: "owlroom::latency",
                        chat_session_id = %chat.id,
                        first_words_ms = took.as_millis() as u64,
                        "Claude answers"
                    );
                }
                Reply::Now
            }
            Some("PermissionRequest") => match run.asks.add(&note, now_ms) {
                Some((ask, answer)) => {
                    let (sessions, chat, pty_id) =
                        (self.sessions.clone(), self.chat.clone(), self.pty_id);
                    let gone = Box::new(move || {
                        if let (Some(sessions), Some(chat)) = (sessions.upgrade(), chat.upgrade()) {
                            sessions.ask_gone(&chat, pty_id, &ask);
                        }
                    });
                    Reply::Later { answer, gone }
                }
                None => Reply::Now,
            },
            _ => return Reply::Now,
        };
        drop(state);
        chat.wake.notify_one();
        reply
    }
}
