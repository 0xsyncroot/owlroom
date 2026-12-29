//! One line of Claude's transcript, as the chat shows it.
//!
//! The format belongs to Claude Code and changes between versions, so every
//! field is optional here and what is unknown is left out.

use serde_json::Value;

use super::super::agents::talk::marked;
use super::super::clean_identity;
use super::super::history::{
    agent_message, clean_prompt, clean_text, is_from_a_person, peer_message,
};
use super::background::{Note, note_of};
use super::chosen::{Chosen, chosen};
use super::context::{self, Told};
use super::teammates::{self, Report};
use super::text::{
    MAX_ID, MAX_TOOL_NAME, MAX_TOOL_TEXT, cap, inside, result_text, short, shorten_json, title,
    without_escapes,
};
use super::{
    Body, ChatEntry, ChatFile, Limit, NoteKind, Place, Queued, ToolStatus, delivery, files, idle,
};

/// Longest text of one entry, in bytes.
const MAX_TEXT: usize = 256 * 1024;
const MAX_NOTE: usize = 4 * 1024;

/// The links and the visible parts of one line.
#[derive(Debug, Default)]
pub(super) struct Row {
    pub uuid: String,
    pub parent: Option<String>,
    /// Lines of one answer share it.
    pub message_id: Option<String>,
    pub items: Vec<Item>,
    /// Sent to Claude from outside, or where it compacted: it may go on from
    /// somewhere earlier.
    pub starts_turn: bool,
    /// Of a kind that is known. The others only lead on to the next one.
    pub known: bool,
    /// The turn before it is over: no tool of it still runs.
    pub ends_tools: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Both stand above, too.
    pub chosen: Chosen,
    /// The tokens in the context. 0 where the conversation was compacted.
    pub used: Option<u64>,
    pub told: Option<Told>,
    /// Where Claude was, and when.
    pub place: Option<(Place, i64)>,
    /// What Claude got from outside, for [`QueueChange::Given`] each.
    pub given: Vec<String>,
    /// Another agent goes on from here: what was known before was about the
    /// last one.
    pub handed_over: bool,
    /// Whether the usage limit was reached with this answer.
    pub limit: Option<Option<Limit>>,
}

impl Row {
    /// A notice without a parent is not a part of the talk, nor is a line of a
    /// kind that nobody knows its end.
    pub(super) fn is_talk(&self) -> bool {
        self.known && (self.parent.is_some() || !self.items.is_empty() || self.starts_turn)
    }
}

#[derive(Debug)]
pub(super) enum Item {
    Entry(ChatEntry),
    Tool { call: String, entry: ChatEntry },
    Result(ToolResult),
}

/// What a tool answered.
#[derive(Debug)]
pub(super) struct ToolResult {
    pub call: String,
    pub text: String,
    pub cut: bool,
    pub failed: bool,
    pub at_ms: i64,
}

impl ToolResult {
    pub(super) fn complete(self, entry: &mut ChatEntry) {
        let started = entry.at_ms;
        if let Body::Tool {
            result,
            status,
            duration_ms,
            cut,
            ..
        } = &mut entry.body
        {
            *result = Some(self.text);
            *status = match self.failed {
                true => ToolStatus::Failed,
                false => ToolStatus::Done,
            };
            *duration_ms = u64::try_from(self.at_ms - started).ok();
            *cut |= self.cut;
        }
    }
}

/// A change to the messages that wait until Claude takes them.
#[derive(Debug)]
pub(super) enum QueueChange {
    Add {
        raw: String,
        at_ms: i64,
    },
    /// The one with this text. Without it, the conversation tells which one:
    /// what Claude got is the next thing in it.
    Take(Option<String>),
    /// Claude has got this. See [`words`].
    Given(String),
    /// A person got this one back to edit it.
    Back(String),
    Clear,
}

/// The messages that wait.
#[derive(Debug, Default)]
pub(super) struct Queue {
    /// Oldest first.
    waiting: Vec<Waiting>,
    /// So many were taken, and nothing said which.
    unnamed: usize,
    /// Taken, but not in the conversation yet.
    taken: Vec<String>,
}

#[derive(Debug)]
struct Waiting {
    raw: String,
    words: String,
    at_ms: i64,
    /// `None`: Claude Code wrote it for itself.
    shown: Option<Queued>,
}

/// The words of another session or of helpers.
struct Message {
    from: String,
    text: String,
    /// Of helpers of this session.
    agent: bool,
}

fn one_message(raw: &str) -> Option<Message> {
    let Some(reports) = teammates::reports(raw) else {
        let (agent, (from, text)) = match agent_message(raw) {
            Some(message) => (true, message),
            None => (false, peer_message(raw)?),
        };
        return Some(Message {
            from,
            text: text.to_string(),
            agent,
        });
    };
    let (mut names, mut texts) = (Vec::new(), Vec::new());
    for report in reports {
        if !names.contains(&report.from) {
            names.push(report.from);
        }
        texts.extend(report.text);
    }
    Some(Message {
        from: names.join(", "),
        text: texts.join("\n\n"),
        agent: true,
    })
}

/// What is the same wherever a message is written. Around what another session
/// wrote, Claude Code puts more while it waits than when it is taken: the way
/// that an answer came, or how to read it.
fn words(raw: &str) -> String {
    match one_message(raw) {
        Some(Message { from, text, .. }) => format!("{from}\n{text}"),
        None => raw.trim().to_string(),
    }
}

/// When Claude has nothing to do it takes all that one session or helper has
/// sent and writes it as one message. These are its parts, if there are any.
fn parts(origin: &Value) -> impl Iterator<Item = &str> {
    let members = origin["members"].as_array().into_iter().flatten();
    members.filter_map(|one| Some(one["body"].as_str()?.trim_matches(['\r', '\n'])))
}

/// The [`words`] of what Claude got, unless that is what a tool answered.
fn given(content: &Value, origin: &Value) -> Vec<String> {
    let is_result = |block: &Value| block["type"] == "tool_result";
    if blocks(content).iter().any(is_result) {
        return Vec::new();
    }
    let text = said(content, &Value::Null).0;
    let text = match text.is_empty() {
        true => teammates::first_text(content),
        false => &text,
    };
    if let Some(Message { from, .. }) = one_message(text) {
        let parts = parts(origin).map(|text| format!("{from}\n{text}"));
        let parts: Vec<_> = parts.collect();
        if !parts.is_empty() {
            return parts;
        }
    }
    let words = Some(words(text)).filter(|words| !words.is_empty());
    words.into_iter().collect()
}

/// More than anybody would wait with.
const MAX_QUEUED: usize = 50;

impl Queue {
    pub(super) fn apply(&mut self, change: QueueChange) {
        match change {
            QueueChange::Add { raw, at_ms } => {
                if self.waiting.len() < MAX_QUEUED {
                    let shown = match one_message(&raw) {
                        Some(message) => Some(Queued {
                            text: clean_prompt(&message.text),
                            from: Some(clean_identity(&message.from)),
                            agent: message.agent,
                            by: None,
                            sender: None,
                        }),
                        None => is_from_a_person(&raw).then(|| Queued {
                            text: clean_prompt(&raw),
                            from: None,
                            agent: false,
                            by: None,
                            sender: None,
                        }),
                    };
                    let words = words(&raw);
                    self.waiting.push(Waiting {
                        raw,
                        words,
                        at_ms,
                        shown,
                    });
                }
            }
            QueueChange::Take(None) => self.unnamed += usize::from(!self.waiting.is_empty()),
            QueueChange::Take(Some(raw)) => {
                let words = words(&raw);
                let at = self.waiting.iter().position(|one| one.raw == raw);
                if let Some(at) = at.or_else(|| self.with(|one| one == words)) {
                    self.waiting.remove(at);
                    if self.taken.len() < MAX_QUEUED {
                        self.taken.push(words);
                    }
                }
            }
            QueueChange::Given(words) => {
                if let Some(at) = self.taken.iter().position(|one| *one == words) {
                    self.taken.remove(at);
                    return;
                }
                let mut at = self.with(|one| one == words);
                if self.unnamed > 0 {
                    self.unnamed -= 1;
                    at = at.or_else(|| self.with(|one| !one.is_empty() && words.contains(one)));
                    at = at.or_else(|| (!self.waiting.is_empty()).then_some(0));
                }
                if let Some(at) = at {
                    self.waiting.remove(at);
                }
            }
            QueueChange::Back(raw) => {
                if let Some(at) = self.waiting.iter().position(|one| one.raw == raw) {
                    self.waiting.remove(at);
                }
            }
            QueueChange::Clear => *self = Self::default(),
        }
    }

    fn with(&self, is_it: impl Fn(&str) -> bool) -> Option<usize> {
        self.waiting.iter().position(|one| is_it(&one.words))
    }

    /// Those of a process that began at `since_ms`: an earlier one took its
    /// queue with it.
    pub(super) fn shown(&self, since_ms: i64) -> Vec<Queued> {
        let waiting = self.waiting.iter().filter(|one| one.at_ms >= since_ms);
        waiting.filter_map(|one| one.shown.clone()).collect()
    }

    /// Also what the chat doesn't show, such as notes about the background.
    pub(super) fn holds_any(&self, since_ms: i64) -> bool {
        let waiting = self.waiting.iter().filter(|one| one.at_ms >= since_ms);
        waiting.count() > self.unnamed
    }
}

/// A line about the queue. These have no place in the chain.
pub(super) fn parse_queue(line: &[u8]) -> Option<QueueChange> {
    // Most lines are not about it, and may be large.
    let start = &line[..line.len().min(200)];
    let mark = b"\"queue-operation\"";
    start.windows(mark.len()).find(|part| part == mark)?;
    let row: Value = serde_json::from_slice(line).ok()?;
    if row["type"] != "queue-operation" {
        return None;
    }
    let raw = row["content"].as_str().map(str::to_string);
    match row["operation"].as_str()? {
        "enqueue" => Some(QueueChange::Add {
            raw: raw?,
            at_ms: row["timestamp"].as_str().map_or(0, millis),
        }),
        "remove" | "dequeue" => Some(QueueChange::Take(raw)),
        // One line for each message that a person gets back. Those of other
        // sessions stay.
        "popAll" if raw.is_some() => Some(QueueChange::Back(raw?)),
        "popAll" | "clear" => Some(QueueChange::Clear),
        _ => None,
    }
}

/// Whether the conversation may go on from this line. See [`Row::is_talk`].
pub(in super::super) fn is_talk(row: &Value) -> bool {
    read(row, 0).is_some_and(|row| row.is_talk())
}

/// Read the line that begins at `offset`. `None` when it is not a part of the
/// conversation: bookkeeping, a subagent's line, or not JSON at all.
pub(super) fn parse(line: &[u8], offset: u64) -> Option<Row> {
    read(&serde_json::from_slice(line).ok()?, offset)
}

/// The same for a line that was parsed before.
pub(super) fn read(row: &Value, offset: u64) -> Option<Row> {
    let text = |key: &str| row.get(key).and_then(Value::as_str);
    let uuid = text("uuid").filter(|id| id.len() <= MAX_ID)?.to_string();
    if row["isSidechain"] == true {
        return None;
    }
    let mut made = Made {
        uuid: &uuid,
        offset,
        at_ms: text("timestamp").map_or(0, millis),
        // The hook of a queued one named the turn that was on.
        prompt_id: text("promptId").filter(|_| text("promptSource") != Some("queued")),
        items: Vec::new(),
    };
    let (mut starts_turn, mut ends_tools, mut known) = (false, false, true);
    let message = &row["message"];
    let (mut model, mut effort) = (None, None);
    let (mut used, mut told, mut limit) = (None, None, None);
    let mut picked = Chosen::default();
    let holder = marked(row);
    match text("type")? {
        "user" if let Some(agent) = holder => {
            made.note(NoteKind::Agent, agent.id(), None);
            (starts_turn, ends_tools) = (true, true);
        }
        "user" => {
            starts_turn = made.user(row);
            told = context::told(row, made.at_ms);
            picked = chosen(row, made.at_ms);
            ends_tools = starts_turn || made.was_interrupted();
        }
        "assistant" => {
            let name = message["model"].as_str().filter(|m| !m.starts_with('<'));
            model = name.map(short);
            effort = text("effort").map(short);
            used = context::used(&message["usage"]);
            limit = Some(limit_of(row));
            made.assistant(message, row["isApiErrorMessage"] == true);
        }
        "system" => {
            starts_turn = text("subtype") == Some("compact_boundary");
            used = starts_turn.then_some(0);
            told = context::told(row, made.at_ms);
            picked = chosen(row, made.at_ms);
            ends_tools = made.system(row);
        }
        "attachment" => made.attachment(&row["attachment"]),
        _ => known = false,
    }
    let attachment = &row["attachment"];
    let given = match text("type")? {
        "user" if row["isCompactSummary"] != true && holder.is_none() => {
            given(&message["content"], &row["origin"])
        }
        "attachment" if attachment["type"] == "queued_command" => {
            given(&attachment["prompt"], &attachment["origin"])
        }
        _ => Vec::new(),
    };
    let items = made.items;
    if let Some(Told::Report(report)) = &told {
        used = Some(report.used);
    }
    // On no branch it says `HEAD`, also outside of any repository.
    let branch = text("gitBranch").filter(|name| !name.is_empty() && *name != "HEAD");
    let place = text("cwd").map(|folder| Place {
        folder: folder.to_string(),
        branch: branch.map(short),
    });
    Some(Row {
        used,
        told,
        limit,
        handed_over: holder.is_some(),
        place: place.map(|place| (place, made.at_ms)),
        given,
        // A compacted conversation goes on after what it was made from.
        parent: text("parentUuid")
            .or_else(|| text("logicalParentUuid"))
            .map(str::to_string),
        message_id: message["id"].as_str().map(str::to_string),
        uuid,
        items,
        starts_turn,
        known,
        ends_tools,
        model: model.or_else(|| Some(picked.model.clone()?.1)),
        effort: effort.or_else(|| Some(picked.effort.clone()?.1)),
        chosen: picked,
    })
}

/// Claude Code says so instead of an answer.
fn limit_of(row: &Value) -> Option<Limit> {
    let quota = &row["quotaLimits"];
    let one_model = row["apiError"] == "model_requires_usage_credits";
    let is_limit = row["isApiErrorMessage"] == true
        && (one_model || row["apiError"] == "usage_limit_reached" || quota["status"] == "rejected");
    is_limit.then(|| Limit {
        until_ms: quota["resetsAt"]
            .as_i64()
            .and_then(|at| at.checked_mul(1000)),
        // Such as `seven_day_opus`. The limits of an account name only a time.
        one_model: one_model
            || quota["rateLimitType"]
                .as_str()
                .is_some_and(|kind| !matches!(kind, "five_hour" | "seven_day" | "overage")),
    })
}

struct Made<'a> {
    uuid: &'a str,
    offset: u64,
    at_ms: i64,
    prompt_id: Option<&'a str>,
    items: Vec<Item>,
}

/// Claude Code's own notice, which a person sends to ask about it.
fn is_pasted(from: Option<&str>, text: &str) -> bool {
    from == Some("human") && text.trim_start().starts_with("[Cross-session ")
}

impl Made<'_> {
    fn entry(&self, body: Body) -> ChatEntry {
        ChatEntry {
            id: entry_id(self.offset, self.items.len(), self.uuid),
            at_ms: self.at_ms,
            prompt_id: None,
            body,
        }
    }

    fn push(&mut self, body: Body) {
        let entry = self.entry(body);
        self.items.push(Item::Entry(entry));
    }

    fn note(&mut self, note: NoteKind, text: &str, duration_ms: Option<u64>) {
        let text = cap(&without_escapes(text), MAX_NOTE).0;
        self.push(Body::Note {
            note,
            text,
            duration_ms,
        });
    }

    fn was_interrupted(&self) -> bool {
        self.items.iter().any(|item| {
            matches!(item, Item::Entry(entry)
                if matches!(entry.body, Body::Note { note: NoteKind::Interrupted, .. }))
        })
    }

    fn prompt(&mut self, text: &str, files: Vec<ChatFile>) {
        let (text, files) = files::of_prompt(text, files);
        let mut entry = self.entry(Body::Prompt {
            text,
            images: files
                .iter()
                .filter(|file| file.media_type.is_some())
                .count() as u32,
            files,
            sender: None,
            unknown_sender: false,
        });
        entry.prompt_id = self.prompt_id.map(str::to_string);
        self.items.push(Item::Entry(entry));
    }

    /// A message of another Claude session, or several that came as one.
    fn peer(&mut self, origin: &Value, raw: &str) {
        let wrapped = peer_message(raw);
        let name = origin["name"].as_str().map(str::to_string);
        let name = name.or_else(|| wrapped.as_ref().map(|(from, _)| from.clone()));
        let text = origin["body"].as_str();
        let text = text.or(wrapped.as_ref().map(|(_, text)| *text));
        let mut texts: Vec<_> = parts(origin).collect();
        if texts.is_empty() {
            texts.push(text.unwrap_or(raw));
        }
        for text in texts {
            self.push(Body::Peer {
                from: clean_identity(name.as_deref().unwrap_or_default()),
                session_id: None,
                text: clean_prompt(text),
                agent: origin["senderTaskId"].is_string(),
            });
        }
    }

    /// What helpers of this session wrote. One that only says that it is done
    /// has no words.
    fn helpers(&mut self, reports: Vec<Report>) {
        for report in reports {
            let from = clean_identity(&report.from);
            match (report.text, report.end) {
                (Some(text), _) => self.push(Body::Peer {
                    from,
                    session_id: None,
                    text: cap(&clean_prompt(&text), MAX_TEXT).0,
                    agent: true,
                }),
                (None, Some((status, _))) => self.push(Body::Task {
                    title: from,
                    status,
                }),
                (None, None) => {}
            }
        }
    }

    /// Claude Code tells Claude that something in the background has ended.
    fn task(&mut self, note: &str) {
        let Some(Note { status, .. }) = note_of(note) else {
            return;
        };
        let summary = clean_text(inside(note, "summary").unwrap_or_default());
        // `Background command "Run the tests" completed (exit code 0)`
        let named = summary
            .split_once('"')
            .and_then(|(_, rest)| rest.rsplit_once('"'));
        let title = named.map_or(&*summary, |(title, _)| title).to_string();
        self.push(Body::Task { title, status });
    }

    /// True when it is something that was sent to Claude.
    fn user(&mut self, row: &Value) -> bool {
        let origin = &row["origin"];
        let from = origin["kind"].as_str();
        let content = &row["message"]["content"];
        if from != Some("human")
            && let Some(reports) = teammates::reports(teammates::first_text(content))
        {
            self.helpers(reports);
            return true;
        }
        if from != Some("human")
            && let Some(done) = idle::read(teammates::first_text(content))
        {
            self.push(done);
            return true;
        }
        if from == Some("peer") {
            self.peer(origin, &said(content, &Value::Null).0);
            return true;
        }
        if from == Some("task-notification") {
            self.task(&said(content, &Value::Null).0);
            return false;
        }
        if row["isCompactSummary"] == true || row["isMeta"] == true {
            return false;
        }
        for block in blocks(content) {
            if let Some(call) = block["tool_use_id"].as_str() {
                let (text, cut) = result_text(&block["content"]);
                self.items.push(Item::Result(ToolResult {
                    call: call.to_string(),
                    text,
                    cut,
                    failed: block["is_error"] == true,
                    at_ms: self.at_ms,
                }));
            }
        }
        if !self.items.is_empty() {
            return false;
        }
        let (text, sent) = said(content, &row["imagePasteIds"]);
        let start = text.trim_start();
        if start.starts_with("[Request interrupted by user") {
            self.note(NoteKind::Interrupted, "", None);
            return false;
        }
        if start.starts_with("<command-name>") || start.starts_with("<command-message>") {
            let command = inside(start, "command-name").unwrap_or_default().trim();
            let args = inside(start, "command-args").unwrap_or_default().trim();
            let line = format!("{command} {args}");
            if from == Some("human") {
                // A command that is a prompt for Claude.
                self.prompt(line.trim(), Vec::new());
            } else if command != "/compact" {
                self.note(NoteKind::Command, line.trim(), None);
            }
            return true;
        }
        if let Some(command) = inside(start, "bash-input").filter(|_| start.starts_with('<')) {
            self.prompt(&format!("!{}", command.trim()), Vec::new());
            return true;
        }
        if start.starts_with('<') && self.command_output(start) {
            return false;
        }
        // Written by Claude Code itself, for Claude.
        let by_harness = from.is_some_and(|kind| kind != "human")
            || start.starts_with("<system-reminder>")
            || start.starts_with("<local-command-");
        if by_harness || (sent.is_empty() && !is_from_a_person(&text) && !is_pasted(from, &text)) {
            return false;
        }
        self.prompt(&text, sent);
        true
    }

    /// What a command printed that Claude did not run. True when it was one.
    fn command_output(&mut self, text: &str) -> bool {
        let shown: Vec<&str> = [
            "local-command-stdout",
            "local-command-stderr",
            "bash-stdout",
            "bash-stderr",
        ]
        .iter()
        .filter_map(|tag| inside(text, tag))
        .collect();
        let output = without_escapes(&shown.join("\n"));
        // The note about compacting says enough.
        if !output.trim().is_empty() && !output.starts_with("Compacted ") {
            self.note(NoteKind::Command, output.trim(), None);
        }
        !shown.is_empty()
    }

    fn assistant(&mut self, message: &Value, is_error: bool) {
        let blocks = message["content"].as_array();
        for block in blocks.map(Vec::as_slice).unwrap_or_default() {
            let text = |key: &str| block[key].as_str().unwrap_or_default();
            match text("type") {
                "text" if is_error => self.note(NoteKind::Error, text("text"), None),
                "text" => {
                    let said = text("text").trim();
                    let nothing = message["model"] == "<synthetic>" || said == "(no content)";
                    if !said.is_empty() && !nothing {
                        let text = cap(said, MAX_TEXT).0;
                        self.push(Body::Text { text });
                    }
                }
                "thinking" if !text("thinking").trim().is_empty() => {
                    let text = cap(text("thinking").trim(), MAX_TEXT).0;
                    self.push(Body::Thinking { text });
                }
                "tool_use" | "server_tool_use" => {
                    let (name, input) = (text("name"), &block["input"]);
                    let (shown, cut) = shorten_json(input, MAX_TOOL_TEXT);
                    let name = cap(name, MAX_TOOL_NAME).0;
                    let entry = self.entry(Body::Tool {
                        title: title(&name, input),
                        name,
                        input: shown,
                        result: None,
                        status: ToolStatus::Running,
                        duration_ms: None,
                        cut,
                    });
                    self.items.push(Item::Tool {
                        call: text("id").to_string(),
                        entry,
                    });
                }
                // What a tool found that runs at Anthropic, such as a search.
                kind if kind.ends_with("_tool_result") => {
                    let content = &block["content"];
                    let error = content["error_code"].as_str();
                    let (text, cut) = match error {
                        Some(code) => (code.to_string(), false),
                        None => result_text(content),
                    };
                    self.items.push(Item::Result(ToolResult {
                        call: text_of(block, "tool_use_id"),
                        text,
                        cut,
                        failed: error.is_some() || block["is_error"] == true,
                        at_ms: self.at_ms,
                    }));
                }
                _ => {}
            }
        }
    }

    /// True when the turn is over.
    fn system(&mut self, row: &Value) -> bool {
        match row["subtype"].as_str().unwrap_or_default() {
            "compact_boundary" => self.note(NoteKind::Compacted, "", None),
            "turn_duration" => {
                self.note(NoteKind::TurnEnd, "", row["durationMs"].as_u64());
                return true;
            }
            "local_command" if !context::is_printed(row) => {
                self.command_output(row["content"].as_str().unwrap_or_default());
            }
            "informational" => {
                let line = row["content"].as_str().unwrap_or_default();
                if let Some(told) = delivery::read(line) {
                    self.push(told);
                }
            }
            _ => {}
        }
        false
    }

    /// A message that arrived in the middle of a turn has no line of its own.
    fn attachment(&mut self, attachment: &Value) {
        self.helpers(teammates::mailbox(attachment));
        if attachment["type"] != "queued_command" {
            return;
        }
        let origin = &attachment["origin"];
        if origin["kind"] != "human"
            && let Some(reports) = teammates::reports(teammates::first_text(&attachment["prompt"]))
        {
            return self.helpers(reports);
        }
        let (text, sent) = said(&attachment["prompt"], &attachment["imagePasteIds"]);
        if origin["kind"] != "human"
            && let Some(done) = idle::read(&text)
        {
            return self.push(done);
        }
        match origin["kind"].as_str() {
            Some("peer") => self.peer(origin, &text),
            Some("task-notification") => self.task(&text),
            None | Some("human")
                if !sent.is_empty()
                    || is_from_a_person(&text)
                    || is_pasted(origin["kind"].as_str(), &text) =>
            {
                self.prompt(&text, sent);
            }
            _ => {}
        }
    }
}

fn text_of(block: &Value, key: &str) -> String {
    block[key].as_str().unwrap_or_default().to_string()
}

/// `<offset>.<n>.<uuid>`: where the entry is, and proof that it still is.
fn entry_id(offset: u64, n: usize, uuid: &str) -> String {
    format!("{offset}.{n}.{uuid}")
}

pub(super) fn read_id(id: &str) -> Option<(u64, usize, &str)> {
    let mut parts = id.splitn(3, '.');
    let offset = parts.next()?.parse().ok()?;
    let n = parts.next()?.parse().ok()?;
    parts.next().map(|uuid| (offset, n, uuid))
}

pub(super) fn millis(timestamp: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(timestamp).map_or(0, |at| at.timestamp_millis())
}

/// The text a person sent, and the files that are in the message itself.
fn said(content: &Value, numbers: &Value) -> (String, Vec<ChatFile>) {
    if let Some(text) = content.as_str() {
        return (text.to_string(), Vec::new());
    }
    let mut text = Vec::new();
    for block in blocks(content) {
        let part = block["text"].as_str().unwrap_or_default();
        if block["type"] == "text" && !part.trim_start().starts_with("<system-reminder>") {
            text.push(part);
        }
    }
    (text.join("\n"), files::in_message(content, numbers))
}

pub(super) fn blocks(content: &Value) -> &[Value] {
    content.as_array().map(Vec::as_slice).unwrap_or_default()
}
