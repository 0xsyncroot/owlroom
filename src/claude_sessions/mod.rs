//! Native Claude CLI sessions, shared between machines.
//!
//! A session is the unmodified interactive `claude` running in a
//! pseudo-terminal on the host. The local window and paired machines watch
//! the same terminal and type into it. All the logic lives here once; the
//! desktop app and `owlroom-server` only say how to start a session
//! ([`ClaudeHost::prepare`]) and forward [`ClaudeHost::changed`].
//!
//! - `hub`: who watches what. Pure and synchronous, no IO.
//! - [`history`]: who sent which prompt.
//! - [`launch`]: the `claude` command line and environment.
//! - `manager`: owns the processes (`native-pty` feature).

#[cfg(feature = "native-pty")]
pub mod activity;
pub mod agents;
pub mod attachments;
#[cfg(feature = "native-pty")]
mod by_whom;
#[cfg(feature = "native-pty")]
pub mod chat;
mod command_line;
#[cfg(feature = "native-pty")]
mod decisions;
mod emoji;
pub mod fork;
mod gist;
#[cfg(feature = "native-pty")]
mod grid;
#[cfg(feature = "native-pty")]
mod hidden;
pub mod history;
pub mod hook;
#[cfg(feature = "native-pty")]
pub mod hub;
#[cfg(feature = "native-pty")]
mod input;
#[cfg(feature = "native-pty")]
mod input_box;
pub mod launch;
#[cfg(feature = "native-pty")]
mod lead;
#[cfg(feature = "native-pty")]
mod lead_tool;
#[cfg(feature = "native-pty")]
mod left_behind;
#[cfg(feature = "native-pty")]
mod looks;
#[cfg(feature = "native-pty")]
pub mod manager;
#[cfg(feature = "native-pty")]
mod message;
#[cfg(feature = "native-pty")]
pub mod mode;
#[cfg(feature = "native-pty")]
pub mod notes;
#[cfg(feature = "native-pty")]
pub mod offers;
#[cfg(feature = "native-pty")]
mod outbox;
pub mod overview;
#[cfg(feature = "native-pty")]
mod own_name;
#[cfg(feature = "native-pty")]
mod paste;
#[cfg(feature = "native-pty")]
pub mod prompt;
#[cfg(feature = "native-pty")]
mod pty;
#[cfg(feature = "native-pty")]
pub mod question;
pub mod reader;
#[cfg(feature = "native-pty")]
pub mod rest;
#[cfg_attr(not(feature = "native-pty"), allow(dead_code))]
pub mod retry;
#[cfg(feature = "native-pty")]
pub mod rewind;
#[cfg(feature = "native-pty")]
mod room;
#[cfg(feature = "native-pty")]
mod rpc;
#[cfg(feature = "native-pty")]
mod screen;
#[cfg(feature = "native-pty")]
mod scrollback;
#[cfg(feature = "native-pty")]
mod senders;
#[cfg(feature = "native-pty")]
pub mod sharing;
mod shim;
#[cfg(feature = "native-pty")]
pub mod side_question;
pub mod step;
#[cfg(feature = "native-pty")]
mod tagging;
#[cfg(feature = "native-pty")]
pub mod take_back;
#[cfg(feature = "native-pty")]
pub mod team;
#[cfg(feature = "native-pty")]
mod team_names;
#[cfg_attr(not(feature = "native-pty"), allow(dead_code))]
mod team_tags;
#[cfg(feature = "native-pty")]
mod usage;
#[cfg(feature = "native-pty")]
mod waiter;
mod windows;

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;

pub use launch::{
    NativeClaudeParams, OPEN_MODE_SETTING, OpenMode, SessionStart, build_native_claude,
    claude_config_dir, claude_transcript_exists, may_open_sessions, session_start,
};
#[cfg(feature = "native-pty")]
pub use manager::ClaudeSessions;
#[cfg(feature = "native-pty")]
pub use outbox::until_in_line;
#[cfg(feature = "native-pty")]
pub use prompt::{NOT_CONFIRMED, NOT_TAKEN, SOMEONE_IS_TYPING, STILL_STARTING, WAITING_FOR_ANSWER};
pub use reader::{Typing, spawn_reader};
pub use windows::{CommandShell, command_shell};

/// Viewer id of this machine's own window. Every other id is a paired
/// machine, which only gets in while the session is shared.
pub const LOCAL_VIEWER: &str = "local";

/// Messages a viewer may fall behind before it is sent a fresh snapshot
/// instead. Use it for every [`OutSink`].
pub const OUT_SINK_CAPACITY: usize = 256;

/// First PTY id of a Claude session. Plain shells count from 1, and a client
/// routes `pty-output` by id alone, so the two ranges must not meet. Below
/// 2^53: the ids travel as JavaScript numbers.
pub const FIRST_PTY_ID: u64 = 1 << 40;

/// Exit code of a process that was told to end: unknown, and no failure.
pub const STOPPED: i32 = -1;

/// Longest name or role shown for a person, in characters.
pub const MAX_IDENTITY_CHARS: usize = 40;

/// What a paired machine is told about a session it may not see. The same
/// words as for one that does not exist.
pub const NOT_FOUND: &str = "Session not found";

/// Why a chat session of another agent (Codex, for example) can't be opened.
/// Clients look for these words and show the normal chat instead.
pub const NOT_CLAUDE: &str = "This is not a Claude session";

/// A person looking at a session. Self-declared, for display only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Viewer {
    pub id: String,
    pub name: String,
    pub role: String,
    /// The same for everybody who looks at this machine, and nobody else's
    /// as long as they are here. The host's own app gives it.
    pub color: Option<u32>,
    /// What they picked to stand for them (see [`clean_emoji`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(skip)]
    connection: Connection,
}

/// How a person came here. No part of who they are, so it makes no
/// difference between two viewers.
#[derive(Debug, Clone, Default)]
struct Connection {
    /// Set once it has ended.
    ended: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pairing: String,
    /// It is no person, but another session of this machine.
    #[cfg_attr(not(feature = "native-pty"), allow(dead_code))]
    is_session: bool,
}

impl PartialEq for Connection {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Connection {}

impl Viewer {
    /// A viewer with a cleaned-up name and role (see [`clean_identity`]).
    pub fn new(id: impl Into<String>, name: &str, role: &str) -> Self {
        Self {
            id: id.into(),
            name: clean_identity(name),
            role: clean_identity(role),
            color: None,
            emoji: None,
            connection: Connection::default(),
        }
    }

    /// The session called `name`, which sends the first prompt of another.
    #[cfg(feature = "native-pty")]
    fn session(name: &str) -> Self {
        let mut session = Self::new("session", name, "");
        session.connection.is_session = true;
        session
    }

    #[cfg(feature = "native-pty")]
    fn is_session(&self) -> bool {
        self.connection.is_session
    }

    pub fn with_color(mut self, color: u32) -> Self {
        self.color = Some(color);
        self
    }

    pub fn with_emoji(mut self, emoji: &str) -> Self {
        self.emoji = Some(clean_emoji(emoji)).filter(|emoji| !emoji.is_empty());
        self
    }

    /// Who it is on this machine, the same after they connect again.
    pub fn person(&self) -> String {
        if self.is_local() {
            return LOCAL_VIEWER.to_string();
        }
        format!("{}\n{}", self.pairing(), self.name.to_lowercase())
    }

    #[cfg(feature = "native-pty")]
    fn called(self, name: String) -> Self {
        Self { name, ..self }
    }

    /// Look like `other` to everybody.
    #[cfg(feature = "native-pty")]
    fn look_like(&mut self, other: &Self) {
        self.name.clone_from(&other.name);
        self.role.clone_from(&other.role);
        self.emoji.clone_from(&other.emoji);
        self.color = other.color.or(self.color);
    }

    /// The host, or somebody who came through the same pairing.
    #[cfg(feature = "native-pty")]
    fn is_same_guest(&self, other: &Self) -> bool {
        match self.is_local() || other.is_local() {
            true => self.is_local() && other.is_local(),
            false => !self.pairing().is_empty() && self.pairing() == other.pairing(),
        }
    }

    /// Someone who may send only until `ended` is set.
    pub fn while_connected(mut self, ended: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        self.connection.ended = Some(ended);
        self
    }

    /// Someone who came through this pairing.
    pub fn paired_as(mut self, pairing: String) -> Self {
        self.connection.pairing = pairing;
        self
    }

    /// Names the pairing they came through, the same for each connection of
    /// it. Empty for the person here. Doesn't open anything.
    pub fn pairing(&self) -> &str {
        &self.connection.pairing
    }

    /// Whether the connection they came through is gone.
    pub fn is_gone(&self) -> bool {
        let ended = self.connection.ended.as_ref();
        ended.is_some_and(|ended| ended.load(std::sync::atomic::Ordering::SeqCst))
    }

    pub fn is_local(&self) -> bool {
        self.id == LOCAL_VIEWER
    }
}

pub use emoji::clean_emoji;

/// Trim, drop control and invisible formatting characters, keep at most
/// [`MAX_IDENTITY_CHARS`]. Names come from other machines and end up in the
/// UI, so a line break or a direction override must not survive. Empty when
/// nothing would be seen.
pub fn clean_identity(raw: &str) -> String {
    clean_name(raw, MAX_IDENTITY_CHARS)
}

/// The same for another kind of name, with at most `longest` characters.
pub(crate) fn clean_name(raw: &str, longest: usize) -> String {
    // One name is one text, however its accents were typed.
    let composed = icu_normalizer::ComposingNormalizerBorrowed::new_nfc().normalize(raw);
    let mut visible = printable(&composed);
    visible.retain(|c| !is_hidden_in_names(c));
    drop_needless_joiners(&mut visible);
    let capped: String = visible.trim().chars().take(longest).collect();
    if capped.chars().all(is_blank) {
        return String::new();
    }
    let joiners = ['\u{200c}', '\u{200d}'];
    capped
        .trim_end_matches(|c: char| c.is_whitespace() || joiners.contains(&c))
        .to_string()
}

/// `raw` on one line, without control and invisible formatting characters.
fn printable(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !is_invisible_format(*c))
        .collect()
}

/// Bidirectional controls and zero-width marks. Joiners (U+200C/U+200D) stay:
/// several scripts and emoji need them.
fn is_invisible_format(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
}

/// What a name has no use for, but could look like someone else's with. A
/// prompt may well contain it.
fn is_hidden_in_names(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{61c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{180e}'
            | '\u{3164}'
            | '\u{ffa0}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

/// Keep a joiner only behind a character that it can change the look of.
/// Behind any other it would only make two equal names different.
fn drop_needless_joiners(name: &mut String) {
    let mut before = '\0';
    name.retain(|c| {
        let is_needed = !matches!(c, '\u{200c}' | '\u{200d}') || takes_joiner(before);
        before = c;
        is_needed
    });
}

/// Letters of the scripts from Arabic to Mongolian and their extensions, and
/// what emoji are made of.
fn takes_joiner(c: char) -> bool {
    matches!(c, '\u{600}'..='\u{109f}' | '\u{1200}'..='\u{139f}' | '\u{1700}'..='\u{1cff}'
        | '\u{a800}'..='\u{abff}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'
        | '\u{10a00}'..='\u{11fff}' | '\u{1e900}'..='\u{1e95f}'
        | '\u{fe0f}' | '\u{2190}'..='\u{2bff}' | '\u{1f000}'..='\u{1faff}')
}

/// Shows nothing by itself.
fn is_blank(c: char) -> bool {
    c.is_whitespace()
        || matches!(c, '\u{34f}' | '\u{200c}' | '\u{200d}' | '\u{2800}'
            | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LastSend {
    pub viewer: Viewer,
    pub at_ms: u64,
}

/// The newest prompt of a session, enough to tell sessions apart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LastPrompt {
    pub id: i64,
    pub at_ms: i64,
    /// Empty when nobody can tell who sent it.
    pub name: String,
    pub role: String,
    pub color: Option<u32>,
    /// One short line.
    pub preview: String,
}

/// What the session is doing, read from its terminal. Why it is idle is in
/// [`LiveSession::waiting`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityState {
    Running,
    Idle,
    Exited,
}

/// Why Claude needs a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitReason {
    /// It asks to use a tool.
    Confirm,
    /// It asked a question.
    Question,
    /// Its plan needs approval.
    Plan,
    /// The turn finished.
    Done,
    /// The turn ended with an API error.
    Failed,
}

impl WaitReason {
    /// Claude shows a prompt that takes the next keys as its answer.
    pub fn needs_answer(self) -> bool {
        matches!(self, Self::Confirm | Self::Question | Self::Plan)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Waiting {
    pub reason: WaitReason,
    /// One line for the user, such as `Bash: npm test`.
    pub detail: Option<String>,
    pub since_ms: u64,
    /// Claude asks this before it takes prompts, so no turn is waiting.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub at_start: bool,
    /// The turn failed because of the API key that Owlroom keeps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<KeyTrouble>,
}

/// What is wrong with the saved API key of a session that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyTrouble {
    /// The address does not accept it.
    Refused,
    /// It was removed, or saved for another address, since the start.
    Gone,
}

/// One of the things that Claude left running at the end of a turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub(crate) struct StillRuns {
    pub id: String,
    /// It works for Claude, which goes on when it is through.
    pub helps: bool,
}

/// What still runs of a session whose turn is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct InBackground {
    /// They work, and Claude goes on when they are through.
    pub helpers: usize,
    /// Such as a development server, which may run for days.
    pub commands: usize,
}

impl InBackground {
    #[cfg(feature = "native-pty")]
    fn of(left: &[StillRuns]) -> Option<Self> {
        let helpers = left.iter().filter(|one| one.helps).count();
        (!left.is_empty()).then_some(Self {
            helpers,
            commands: left.len() - helpers,
        })
    }
}

/// The permission flag a session was started with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Claude runs commands without asking.
    Bypass,
    /// Bypass was wanted, but Claude does not allow it as root.
    AutoRoot,
    /// None: the person's own CLI settings decide.
    #[default]
    Cli,
    /// An explicit level or plan mode, or code from a fork.
    Limited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LiveSession {
    pub chat_session_id: String,
    pub workspace_id: String,
    pub pty_id: u64,
    pub state: ActivityState,
    pub shared: bool,
    pub cols: u16,
    pub rows: u16,
    pub viewers: Vec<Viewer>,
    /// Ids of the viewers typing right now.
    pub typing: Vec<String>,
    pub last_send: Option<LastSend>,
    /// What Claude needs a person for, when it said so.
    pub waiting: Option<Waiting>,
    /// When `state` or `waiting` last changed.
    pub state_since_ms: u64,
    pub started_at_ms: u64,
    pub permission_mode: PermissionMode,
    /// The newest prompt in the session's history.
    pub last_prompt: Option<LastPrompt>,
    /// The oldest one that is no command, to call the session by.
    pub first_prompt: Option<LastPrompt>,
    /// Who ended the process. `None` while it runs, when it ended by itself,
    /// and when the app ended it.
    pub stopped_by: Option<Viewer>,
    /// Somebody mentioned the person this is for, who has not looked since.
    pub tagged: bool,
    /// Those who were asked something since the last message of a person.
    pub waiting_for: Vec<Asked>,
    /// The lead session that opened this one.
    pub parent_session_id: Option<String>,
    pub is_lead: bool,
    /// What other Claude sessions call it, when it was given a name.
    pub claude_name: Option<String>,
    /// What it does right now. `None` when it doesn't work, or only thinks
    /// and writes. It changes at most once a second.
    pub step: Option<step::ClaudeStep>,
    /// Its model service fails, and it tries again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<retry::Retry>,
    /// What Claude left running at the end of its last turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_background: Option<InBackground>,
    /// Its process was ended because nobody used it. It starts again, in the
    /// same conversation, when somebody opens it or writes to it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub resting: bool,
    /// How Claude's last answer begins, for a notice on this machine.
    #[serde(skip)]
    pub gist: Option<String>,
    /// Who runs in it.
    pub agent: agents::SessionAgent,
    /// What another agent than Claude printed last, when it ended before it
    /// took a message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_lines: Option<String>,
}

/// Somebody whose answer a session needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asked {
    pub name: String,
    pub role: String,
    pub color: Option<u32>,
}

/// Terminal output for one viewer. `offset` counts the bytes the process has
/// printed so far, up to and including this message.
#[derive(Debug, Clone)]
pub enum PtyOut {
    /// What is already on the screen. `reset`: clear the terminal first, this
    /// viewer missed output.
    Snapshot {
        pty_id: u64,
        offset: u64,
        bytes: Arc<[u8]>,
        reset: bool,
    },
    Data {
        pty_id: u64,
        offset: u64,
        bytes: Arc<[u8]>,
    },
    Exit {
        pty_id: u64,
        /// [`STOPPED`] when a person or the app ended the process.
        code: Option<i32>,
        stopped_by: Option<Viewer>,
    },
    /// Not terminal output: a change in the chat of a session.
    #[cfg(feature = "native-pty")]
    Chat(chat::ChatOut),
}

impl PtyOut {
    /// The terminal it belongs to, if any.
    pub fn pty_id(&self) -> Option<u64> {
        match self {
            Self::Snapshot { pty_id, .. }
            | Self::Data { pty_id, .. }
            | Self::Exit { pty_id, .. } => Some(*pty_id),
            #[cfg(feature = "native-pty")]
            Self::Chat(_) => None,
        }
    }
}

/// Where a viewer's output goes. One per window or connection; it may carry
/// several sessions. Create it with [`OUT_SINK_CAPACITY`].
pub type OutSink = tokio::sync::mpsc::Sender<PtyOut>;

impl LiveSession {
    /// Claude works, or helpers that it started still do.
    pub fn works(&self) -> bool {
        let helps = || self.in_background.is_some_and(|left| left.helpers > 0);
        self.state == ActivityState::Running || self.state == ActivityState::Idle && helps()
    }
}

/// An [`OutSink`] and its receiving end.
pub fn out_channel() -> (OutSink, tokio::sync::mpsc::Receiver<PtyOut>) {
    tokio::sync::mpsc::channel(OUT_SINK_CAPACITY)
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenReply {
    pub session: LiveSession,
    /// False when this call started the process.
    pub reused: bool,
    /// The caller's own id in `session.viewers`; two people may share a name.
    pub viewer_id: String,
}

/// A `claude` command ready for a PTY. `env` and `env_remove` apply on top of
/// this process's own environment.
#[derive(Clone)]
pub struct NativeCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub env_remove: Vec<OsString>,
    /// Type this prompt once the CLI is ready, because it can't go on the
    /// command line (see [`launch`]).
    pub paste_prompt: Option<String>,
    /// What `args` say about permissions, for the UI.
    pub permission_mode: PermissionMode,
    /// Somebody is to sign in on Claude's own screen, which stands where the
    /// input box belongs until they are through with it.
    pub signs_in: bool,
    /// Set when this is not Claude.
    pub other: Option<Box<agents::OtherRun>>,
}

/// Names only: the environment holds the user's secrets.
impl std::fmt::Debug for NativeCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeCommand")
            .field("program", &self.program)
            .field("args", &self.args.len())
            .field("cwd", &self.cwd)
            .field("env", &self.env.iter().map(|(k, _)| k).collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// What the machine that runs the sessions provides.
// `async_trait` adds `#[must_use]` to the boxed futures it generates, which
// newer clippy flags as `double_must_use`.
#[allow(clippy::double_must_use)]
#[async_trait::async_trait]
pub trait ClaudeHost: Send + Sync {
    /// Build the command for a session that has no process yet, and save its
    /// Claude session id. Returns the workspace id with it. Fails when the
    /// session does not exist, and with [`NOT_CLAUDE`] when another agent
    /// runs it.
    async fn prepare(
        &self,
        chat_session_id: &str,
        initial_prompt: Option<&str>,
    ) -> Result<(String, NativeCommand), String>;

    /// Something other than output changed: emit `claude-session-changed`.
    /// Calls arrive one at a time and in order. Must return quickly and must
    /// not call back into `ClaudeSessions`.
    fn changed(&self, session: &LiveSession);

    /// Claude moved on to another conversation of its own (`/clear`,
    /// `/resume`). Save the id, or a restart reopens the old one. May block.
    fn claude_session_id(&self, _chat_session_id: &str, _claude_session_id: &str) {}

    /// The process [`Self::prepare`] described never ran. Must return quickly.
    fn not_started(&self, _chat_session_id: &str) {}

    /// The session was named after its first prompt: emit `session-renamed`.
    fn renamed(&self, _chat_session_id: &str, _name: &str) {}

    /// The session `lead` opened another one: it may do what `lead` may, no
    /// more. Must return quickly.
    fn opened_by(&self, _chat_session_id: &str, _lead: &str) {}

    /// Tell the app's own windows, and through it whoever gets this event.
    /// Must return quickly.
    fn emit(&self, _event: &str, _payload: serde_json::Value) {}

    /// The history of a session has a new entry: emit
    /// [`activity::ACTIVITY_EVENT`], to those who may read the session.
    #[cfg(feature = "native-pty")]
    fn activity(&self, _entry: &activity::Activity) {}

    /// What the person at this machine is and was called here. May block.
    fn own_names(&self) -> Vec<String> {
        Vec::new()
    }

    /// Whether the person who owns this computer can answer what Claude asks
    /// before it takes prompts. If not, whoever is paired may.
    fn has_its_own_person(&self) -> bool {
        true
    }

    /// Where the history of the sessions is kept. May block.
    fn open_db(&self) -> Result<crate::db::Database, String> {
        Err("This host keeps no history".to_string())
    }
}

/// Now, for measuring and for showing.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    pub at: std::time::Instant,
    /// Milliseconds since the Unix epoch.
    pub ms: u64,
}

impl Moment {
    pub fn now() -> Self {
        let since_epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        Self {
            at: std::time::Instant::now(),
            ms: since_epoch.map_or(0, |d| d.as_millis() as u64),
        }
    }
}

/// What this thread has worked so far. Unlike a clock it doesn't run while
/// other programs have the processor.
#[cfg(test)]
fn work_done() -> std::time::Duration {
    #[cfg(unix)]
    {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: it writes one `timespec`.
        let failed = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) };
        assert_eq!(failed, 0);
        std::time::Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
    }
    #[cfg(not(unix))]
    {
        static START: std::sync::LazyLock<std::time::Instant> =
            std::sync::LazyLock::new(std::time::Instant::now);
        START.elapsed()
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    #[test]
    fn names_are_trimmed_stripped_and_capped() {
        let v = Viewer::new("c1", "  Ma\u{7}i\u{202e}\r\n ", "\tBA ");
        assert_eq!((v.name.as_str(), v.role.as_str()), ("Mai", "BA"));
        assert_eq!(clean_identity(&"ệ".repeat(90)).chars().count(), 40);
        assert_eq!(clean_identity("a\nb"), "a b");
        assert_eq!(clean_identity(" \u{0}\u{1b} "), "");
        for hidden in
            "\u{61c}\u{ad}\u{180e}\u{115f}\u{1160}\u{3164}\u{ffa0}\u{e0041}\u{e007f}\u{206a}\u{206f}\u{fff9}\u{fffb}".chars()
        {
            assert_eq!(clean_identity(&format!("M{hidden}ai")), "Mai", "{hidden:?}");
            assert_eq!(clean_identity(&format!("{hidden} {hidden}")), "");
        }
        // Joiners stay where they join something.
        assert_eq!(clean_identity("\u{200d}\u{200c}\u{fe0f}\u{2800}"), "");
        assert_eq!(clean_identity("👩\u{200d}💻"), "👩\u{200d}💻");
        for needed in ["می\u{200c}خواهم", "क्\u{200d}ष", "❤\u{fe0f}\u{200d}🔥"] {
            assert_eq!(clean_identity(needed), needed);
        }
        // Between other letters they only make two names look the same.
        for joined in [
            "M\u{200d}ai",
            "Mai\u{200c}",
            "M\u{200c}\u{200d}ai",
            "\u{200d}Mai",
        ] {
            assert_eq!(clean_identity(joined), "Mai", "{joined:?}");
        }
        assert_eq!(clean_identity("می\u{200c} "), "می");
        assert_eq!(clean_identity("می\u{200c}\u{200c}خواهم"), "می\u{200c}خواهم");
        assert!(!v.is_local());
    }

    #[test]
    fn the_wire_shape_is_snake_case() {
        let session = LiveSession {
            agent: agents::SessionAgent::Claude,
            last_lines: None,
            chat_session_id: "s".into(),
            workspace_id: "w".into(),
            pty_id: FIRST_PTY_ID,
            state: ActivityState::Running,
            shared: true,
            cols: 80,
            rows: 24,
            viewers: vec![Viewer::new(LOCAL_VIEWER, "A", "Dev")],
            typing: vec![],
            last_send: None,
            waiting: Some(Waiting {
                reason: WaitReason::Confirm,
                detail: None,
                since_ms: 1,
                at_start: false,
                key: None,
            }),
            state_since_ms: 1,
            started_at_ms: 1,
            permission_mode: PermissionMode::AutoRoot,
            last_prompt: None,
            first_prompt: None,
            stopped_by: None,
            tagged: false,
            waiting_for: vec![],
            parent_session_id: None,
            is_lead: false,
            claude_name: None,
            step: None,
            retry: None,
            in_background: None,
            resting: false,
            gist: Some("Done.".into()),
        };
        let v = serde_json::to_value(&session).unwrap();
        assert_eq!(v.get("gist"), None, "only for notices here");
        assert_eq!(v["state"], "running");
        assert_eq!(v["waiting"]["reason"], "confirm");
        assert_eq!(v["permission_mode"], "auto_root");
        assert_eq!(v["chat_session_id"], "s");
        assert_eq!(v["viewers"][0]["role"], "Dev");
        assert_eq!(v["last_prompt"], serde_json::Value::Null);
        assert_eq!(v["stopped_by"], serde_json::Value::Null);
        assert_eq!(v["step"], serde_json::Value::Null);
        const { assert!(FIRST_PTY_ID < 1 << 53) };
    }
}
