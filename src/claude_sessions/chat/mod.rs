//! A session shown as a chat.
//!
//! The answers still come from the interactive `claude` in its terminal. This
//! module only watches it from three sides and joins what it sees:
//!
//! - [`follow`]: the transcript that Claude writes, which has every finished
//!   part of the conversation, also of a session that no longer runs.
//! - [`live`]: the text Claude is writing right now, from its
//!   `MessageDisplay` hook.
//! - [`ask`]: what Claude asks, from its `PermissionRequest` hook, which can
//!   also carry the answer back.
//!
//! The hooks come in through [`http`]. Where they are turned off there is no
//! `live` and no `ask`, and the transcript still fills the chat.

mod ask;
mod background;
mod branch;
mod calls;
mod chosen;
mod coming;
mod context;
mod delivery;
mod earlier;
mod files;
mod follow;
mod given_back;
mod http;
mod idle;
mod kept;
mod lines;
mod live;
mod place;
mod plan;
mod proxy;
mod ready;
pub(super) mod refusal;
mod rewound;
mod row;
mod state;
mod step;
mod tail;
mod teammates;
mod text;
mod title;
mod transcript;
mod usage;
mod who;

use serde::{Deserialize, Serialize};

use super::overview::TaskStatus;
use super::question::ClaudeQuestion;
use super::side_question::SideQuestion;

pub(super) use background::Background;
pub use coming::Held;
pub(super) use coming::{Announced, Go, Sent, has_pictures};
pub use context::{ContextList, ContextPart, ContextReport, ContextUse};
pub use earlier::{Conversation, Conversations, OpenIn};
pub(super) use http::{LEAD_PATH, Pass, Receiver, Reply, hooks, port};
pub(super) use kept::Kept;
pub(super) use lines::is_written;
pub(super) use place::Transcript;
pub(super) use proxy::is_avoided as avoids_proxies;
pub use rewound::{Point, Points};
pub(super) use row::is_talk;
pub use state::{ChatOut, Chats};
pub(super) use step::Steps;
pub(super) use title::{of_resumed as name_resumed, read as title_of, take_over as use_title};
pub(super) use transcript::{MAX_GAP, USUAL_GAP};
pub(super) use usage::utc;

/// The ask was answered, or is no longer open.
pub const ASK_OVER: &str = "ASK_OVER";
/// The page that was asked for belongs to an earlier conversation.
pub const CHAT_CHANGED: &str = "CHAT_CHANGED";
/// The event a subscriber receives, see [`ChatEvent`].
pub const CHAT_EVENT: &str = "claude-session-chat";

/// Who sent a prompt from another machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sender {
    pub name: String,
    pub role: Option<String>,
    pub color: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    Compacted,
    Interrupted,
    Error,
    Command,
    TurnEnd,
    /// Another agent goes on from here. Its text says which, see
    /// [`SessionAgent::id`](super::agents::SessionAgent::id).
    Agent,
}

/// What became of a message between two sessions. Claude Code asks a person
/// first when the two are not equally free to act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    /// Somebody has to allow it in the other session.
    Held,
    /// Somebody did.
    Released,
    Denied,
    /// It didn't arrive for another reason.
    Lost,
    /// One for this session: somebody has to allow it here.
    Asks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// Can be loaded with its index.
    Image,
    File,
}

/// A file that went with a prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatFile {
    pub index: usize,
    pub name: String,
    pub kind: FileKind,
    pub media_type: Option<String>,
    /// The 3 of its mark `[Image #3]`, which Claude's answers may name.
    pub number: Option<u64>,
}

/// A picture out of the conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Picture {
    pub media_type: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    Prompt {
        /// As the person typed it. Empty when there are only files.
        text: String,
        images: u32,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        files: Vec<ChatFile>,
        /// `None`: it was sent on the machine that runs the session, or
        /// nobody knows.
        sender: Option<Sender>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        unknown_sender: bool,
    },
    /// Another Claude session wrote.
    Peer {
        /// Empty on paired machines when they may not see that session.
        from: String,
        /// `None` when nobody can tell which one it is.
        session_id: Option<String>,
        text: String,
        /// A subagent of this session wrote.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        agent: bool,
    },
    /// Something that ran in the background has ended.
    Task {
        title: String,
        status: TaskStatus,
    },
    /// Markdown.
    Text {
        text: String,
    },
    Thinking {
        text: String,
    },
    Tool {
        name: String,
        title: String,
        /// JSON.
        input: String,
        result: Option<String>,
        status: ToolStatus,
        duration_ms: Option<u64>,
        /// `input` or `result` was longer.
        cut: bool,
    },
    Note {
        note: NoteKind,
        text: String,
        duration_ms: Option<u64>,
    },
    Delivery {
        state: DeliveryState,
        /// The other one. Empty when it has no name, and on paired machines
        /// when they may not see it.
        session: String,
        /// Why it was [`Lost`](DeliveryState::Lost), or how the message
        /// begins that [`Asks`](DeliveryState::Asks).
        text: String,
    },
    /// Claude had asked to be told when another session is done.
    Idle {
        /// As in [`Body::Delivery`].
        session: String,
        /// False when it ended before, or nobody can tell.
        done: bool,
        /// How the last answer there begins, if it is known.
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatEntry {
    pub id: String,
    pub at_ms: i64,
    /// Claude's id for a prompt and all that followed from it. Only prompts
    /// have it, but not one that waited in the queue.
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt_id: Option<String>,
    #[serde(flatten)]
    pub body: Body,
}

impl ChatEntry {
    /// Roughly, in bytes.
    fn size(&self) -> usize {
        200 + match &self.body {
            Body::Prompt { text, files, .. } => {
                text.len()
                    + files
                        .iter()
                        .map(|file| 100 + file.name.len())
                        .sum::<usize>()
            }
            Body::Text { text } | Body::Thinking { text } | Body::Note { text, .. } => text.len(),
            Body::Peer { from, text, .. } => from.len() + text.len(),
            Body::Task { title, .. } => title.len(),
            Body::Delivery { session, text, .. } | Body::Idle { session, text, .. } => {
                session.len() + text.len()
            }
            Body::Tool {
                name,
                title,
                input,
                result,
                ..
            } => name.len() + title.len() + input.len() + result.as_ref().map_or(0, String::len),
        }
    }
}

/// What Claude is writing right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LiveText {
    pub message_id: String,
    pub text: String,
    /// `text` is only what comes after this much of the text in the event
    /// before, counted as JavaScript does. See [`Opening::only_added`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<usize>,
}

/// How a client wants a chat.
#[derive(Debug, Clone, Default)]
pub struct Opening {
    /// How many entries, from the end.
    pub limit: Option<u64>,
    /// So that the client can leave this one, and not a later one.
    pub name: Option<String>,
    /// It keeps the text Claude is writing, so events say only what was added
    /// to it. Older clients get all of it with every event.
    pub only_added: bool,
}

/// A message that waits until Claude takes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Queued {
    pub text: String,
    /// The Claude session that sent it. `None` for a person's.
    pub from: Option<String>,
    /// As in a [`Body::Peer`]. One without a name is called by its id.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub agent: bool,
    /// The viewer who sent it. `None` when it was typed in the terminal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// As in a [`Body::Prompt`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender: Option<Sender>,
}

/// A message that a person has sent and that has not reached Claude yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Coming {
    /// The viewer who sent it.
    pub by: String,
    /// The beginning of a long one.
    pub text: String,
    pub images: u32,
    /// The names of the other files.
    pub files: Vec<String>,
    /// `None`: it was sent on the machine that runs the session.
    pub sender: Option<Sender>,
    /// It waits for something, and may be taken back until that is over.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<Held>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AskKind {
    Question,
    Plan,
    Confirm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AskOption {
    pub label: String,
    pub description: String,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AskQuestion {
    pub question: String,
    pub header: String,
    pub multi_select: bool,
    pub options: Vec<AskOption>,
}

/// What Claude waits for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaudeAsk {
    pub id: String,
    pub at_ms: i64,
    pub kind: AskKind,
    pub questions: Vec<AskQuestion>,
    /// Which of them have an answer. Claude gets them when all have one.
    pub given: Vec<GivenAnswer>,
    /// Markdown.
    pub plan: Option<String>,
    pub tool: Option<String>,
    /// What the tool would do, for people. It says so when it isn't all.
    pub detail: Option<String>,
    /// The input of the tool as JSON, as Claude sent it: hidden characters
    /// are still in it.
    pub input: Option<String>,
    /// There is more than is sent here, so nobody can allow it from here.
    pub cut: bool,
}

/// The answer to one of several questions. Everybody sees it at once, so that
/// nobody answers the same question again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GivenAnswer {
    /// Its place among the questions.
    pub question: usize,
    pub answer: String,
    pub name: String,
    pub role: String,
    pub color: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AskAnswer {
    /// By question.
    Answers {
        answers: std::collections::BTreeMap<String, String>,
    },
    Allow,
    Deny {
        #[serde(default)]
        message: Option<String>,
    },
}

/// What is true now, whatever a client has missed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Current {
    pub live: Option<LiveText>,
    pub ask: Option<ClaudeAsk>,
    /// What Claude asks in its terminal only, before it takes prompts or
    /// about another folder.
    pub question: Option<ClaudeQuestion>,
    /// What a person asked besides the conversation, with `/btw`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<SideQuestion>,
    pub queued: Vec<Queued>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coming: Vec<Coming>,
    /// Claude takes prompts in this run: the questions it starts with, such
    /// as whether to trust the folder, are over.
    pub started: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// How much Claude asks, by its own names such as `acceptEdits`. `None`
    /// also while nothing runs: the next start has its own.
    pub permission_mode: Option<String>,
    pub context: ContextUse,
    /// The last answer was that the usage limit is reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<Limit>,
    /// Where Claude works when that isn't in the folder it was started in: it
    /// was sent somewhere else with `/cd`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved_to: Option<Place>,
}

/// What an agent may use is used up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Limit {
    /// `None` when it did not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until_ms: Option<i64>,
    /// Other models still answer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub one_model: bool,
}

/// A folder that Claude works in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    pub folder: String,
    pub branch: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatPage {
    /// Another one is another conversation: open the chat again.
    pub epoch: u64,
    pub seq: u64,
    /// Oldest first.
    pub entries: Vec<ChatEntry>,
    pub has_more: bool,
    #[serde(flatten)]
    pub current: Current,
}

#[derive(Debug, Clone, Serialize)]
pub struct OlderEntries {
    pub entries: Vec<ChatEntry>,
    pub has_more: bool,
}

/// Payload of [`CHAT_EVENT`].
#[derive(Debug, Clone, Serialize)]
pub struct ChatEvent {
    pub chat_session_id: String,
    pub epoch: u64,
    /// One more than in the event before.
    pub seq: u64,
    /// Each replaces the entry with its id, or is new.
    pub upserts: Vec<ChatEntry>,
    #[serde(flatten)]
    pub current: Current,
    /// See [`ChatOut::message`].
    #[serde(skip)]
    message: std::sync::OnceLock<tokio_tungstenite::tungstenite::Utf8Bytes>,
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod transcript_tests;
