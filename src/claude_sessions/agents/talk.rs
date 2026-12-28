//! Lines of Claude Code's conversation file for what another agent said.
//!
//! Claude must be able to go on from them, so they keep the rules of its API:
//! each line names the one before it, and the answer to a tool call comes
//! right after the call.

use serde_json::{Value, json};

use super::SessionAgent;

/// Of one tool answer. Claude reads all of it when it goes on from here.
const MAX_RESULT: usize = 30_000;
const MAX_TOOL_NAME: usize = 64;
/// Written into every line, where Claude Code has its own version. A newer
/// Claude Code reads the lines of an older one.
const VERSION: &str = "2.1.0";

/// The attachment with what a hook added to the conversation.
pub(super) const HOOK_SAID: &str = "hook_additional_context";

/// The field of our own in a line that says who goes on from there.
pub(in super::super) const MARK: &str = "owlroom";

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Said {
    /// By a person.
    Prompt(String),
    /// What the agent was told about it, see `by_whom`.
    Note(String),
    Text(String),
    Call {
        id: String,
        name: String,
        input: Value,
    },
    Answer {
        id: String,
        text: String,
        failed: bool,
    },
    /// The turn is over.
    Over {
        duration_ms: Option<u64>,
    },
    /// A person stopped it.
    Stopped,
    Failed {
        why: String,
        limit: Option<Limit>,
    },
}

/// The agent has used up what its account may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Limit {
    /// Seconds since 1970. `None`: it did not say.
    pub until: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Line {
    pub said: Said,
    /// RFC 3339.
    pub at: String,
}

/// A call that has no answer yet. Its id is only good for one conversation of
/// the agent, and this file may hold several: here it gets one of its own.
#[derive(Clone)]
struct Open {
    theirs: String,
    ours: String,
}

#[derive(Clone)]
pub(super) struct Talk {
    agent: SessionAgent,
    /// The file's id, as every line has it.
    pub id: String,
    cwd: String,
    /// The line before the next one.
    parent: Option<String>,
    pub model: Option<String>,
    /// Calls without an answer, and the message they were made in.
    open: Vec<Open>,
    message: String,
    /// What was said while a call was open.
    held: Vec<Line>,
}

impl Talk {
    pub(super) fn new(
        agent: SessionAgent,
        id: String,
        cwd: String,
        parent: Option<String>,
    ) -> Self {
        Self {
            agent,
            id,
            cwd,
            parent,
            model: None,
            open: Vec::new(),
            message: String::new(),
            held: Vec::new(),
        }
    }

    /// The lines for what was said now. Some of it may wait for the answer to
    /// a call.
    pub(super) fn take(&mut self, line: Line) -> Vec<Value> {
        let mut rows = Vec::new();
        self.add(line, &mut rows);
        rows
    }

    /// Nothing answers the open calls any more.
    pub(super) fn close(&mut self, at: &str) -> Vec<Value> {
        let mut rows = Vec::new();
        self.give_up(at, &mut rows);
        rows
    }

    fn add(&mut self, line: Line, rows: &mut Vec<Value>) {
        let at = line.at.as_str();
        match line.said {
            Said::Answer { id, text, failed } => {
                // Claude's API refuses an answer that nobody asked for.
                let Some(known) = self.open.iter().position(|open| open.theirs == id) else {
                    return;
                };
                let call = self.open.remove(known);
                rows.push(self.answer(&call, &text, failed, at));
                if self.open.is_empty() {
                    self.release(rows);
                }
            }
            Said::Over { .. } | Said::Stopped | Said::Failed { .. } if !self.open.is_empty() => {
                self.give_up(at, rows);
                self.add(line, rows);
            }
            Said::Call { .. } if self.held.is_empty() => self.say(line, rows),
            _ if !self.open.is_empty() => self.held.push(line),
            _ => self.say(line, rows),
        }
    }

    fn release(&mut self, rows: &mut Vec<Value>) {
        for line in std::mem::take(&mut self.held) {
            self.add(line, rows);
        }
    }

    fn give_up(&mut self, at: &str, rows: &mut Vec<Value>) {
        while !self.open.is_empty() {
            for call in std::mem::take(&mut self.open) {
                rows.push(self.answer(&call, "It gave no answer.", true, at));
            }
            self.release(rows);
        }
    }

    fn say(&mut self, line: Line, rows: &mut Vec<Value>) {
        let at = line.at.as_str();
        let row = match line.said {
            Said::Prompt(text) if !text.trim().is_empty() => self.user(json!(text), at),
            Said::Note(text) => self.note(&text, at),
            Said::Text(text) if !text.trim().is_empty() => {
                self.assistant(json!({"type": "text", "text": text}), at)
            }
            Said::Call { id, name, input } => {
                let ours = format!("toolu_{}", new_id().replace('-', ""));
                if self.open.is_empty() {
                    self.message = new_id();
                }
                let (name, input) = (tool_name(&name), tool_input(input));
                let block = json!({"type": "tool_use", "id": ours, "name": name, "input": input});
                self.open.push(Open { theirs: id, ours });
                self.assistant(block, at)
            }
            Said::Over { duration_ms } => {
                let mut row = self.system("turn_duration", at);
                row["durationMs"] = json!(duration_ms);
                row
            }
            Said::Stopped => {
                let text = json!({"type": "text", "text": "[Request interrupted by user]"});
                self.user(json!([text]), at)
            }
            Said::Failed { why, limit } => {
                let mut row = self.assistant(json!({"type": "text", "text": why}), at);
                row["message"]["model"] = json!("<synthetic>");
                row["isApiErrorMessage"] = json!(true);
                row["error"] = json!(if limit.is_some() {
                    "rate_limit"
                } else {
                    "unknown"
                });
                if let Some(limit) = limit {
                    // As Claude Code writes it for itself.
                    row["apiError"] = json!("usage_limit_reached");
                    row["quotaLimits"] = json!({"status": "rejected", "resetsAt": limit.until});
                }
                row
            }
            _ => return,
        };
        rows.push(row);
    }

    fn answer(&mut self, call: &Open, text: &str, failed: bool, at: &str) -> Value {
        let block = json!({
            "type": "tool_result",
            "tool_use_id": call.ours,
            "content": shortened(text),
            "is_error": failed,
        });
        self.user(json!([block]), at)
    }

    fn row(&mut self, kind: &str, at: &str) -> Value {
        let uuid = new_id();
        let parent = self.parent.replace(uuid.clone());
        json!({
            "parentUuid": parent,
            "isSidechain": false,
            "userType": "external",
            "cwd": self.cwd,
            "sessionId": self.id,
            "version": VERSION,
            "type": kind,
            "uuid": uuid,
            "timestamp": at,
        })
    }

    fn system(&mut self, subtype: &str, at: &str) -> Value {
        let mut row = self.row("system", at);
        row["subtype"] = json!(subtype);
        row["isMeta"] = json!(true);
        row
    }

    fn user(&mut self, content: Value, at: &str) -> Value {
        let mut row = self.row("user", at);
        row["message"] = json!({"role": "user", "content": content});
        row
    }

    /// As Claude Code writes down what a hook said about a message.
    fn note(&mut self, text: &str, at: &str) -> Value {
        const EVENT: &str = "UserPromptSubmit";
        let mut row = self.row("attachment", at);
        row["attachment"] = json!({
            "type": HOOK_SAID,
            "content": [text],
            "hookName": EVENT,
            "toolUseID": format!("hook-{}", new_id()),
            "hookEvent": EVENT,
        });
        row
    }

    fn assistant(&mut self, block: Value, at: &str) -> Value {
        let id = match self.open.is_empty() {
            true => new_id(),
            // Calls that were made together.
            false => self.message.clone(),
        };
        let mut row = self.row("assistant", at);
        row["message"] = json!({
            "id": format!("msg_{}", id.replace('-', "")),
            "type": "message",
            "role": "assistant",
            "model": self.model.as_deref().unwrap_or(self.agent.id()),
            "content": [block],
            "stop_reason": null,
            "stop_sequence": null,
            "usage": {"input_tokens": 0, "output_tokens": 0},
        });
        row
    }

    /// Says who goes on from here, to Claude and to the chat.
    pub(super) fn mark(&mut self, before: SessionAgent, at: &str) -> Value {
        let (now, before) = (self.agent, before.name());
        let text = match now {
            SessionAgent::Claude => format!(
                "You, Claude Code, go on with this session now. What stands between the note \
                 before this one and here was said and done by {before}, another coding agent, \
                 in the same folder. You did not run those commands yourself, and files may \
                 have changed."
            ),
            other => format!(
                "From here on, {}, another coding agent, goes on with this session in the same \
                 folder. The answers and tool calls below are not Claude Code's.",
                other.name()
            ),
        };
        let content = format!("<system-reminder>\n{text}\n</system-reminder>");
        let mut row = self.user(json!(content), at);
        row["isMeta"] = json!(true);
        row[MARK] = json!({"agent": now.id()});
        row
    }
}

/// Who goes on from this line, if it says so.
pub(in super::super) fn marked(row: &Value) -> Option<SessionAgent> {
    SessionAgent::from_id(row.get(MARK)?["agent"].as_str()?)
}

pub(super) fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Claude's API takes only these characters in the name of a tool.
fn tool_name(name: &str) -> String {
    let plain = |c: char| match c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
        true => c,
        false => '_',
    };
    let name: String = name.chars().map(plain).take(MAX_TOOL_NAME).collect();
    match name.is_empty() {
        true => "tool".to_string(),
        false => name,
    }
}

/// And only an object as what the tool got.
fn tool_input(input: Value) -> Value {
    match input {
        Value::Object(_) => input,
        Value::Null => json!({}),
        other => json!({ "input": other }),
    }
}

/// The start and the end of a long text.
fn shortened(text: &str) -> String {
    if text.len() <= MAX_RESULT {
        return text.to_string();
    }
    let start = text.floor_char_boundary(MAX_RESULT * 2 / 3);
    let end = text.ceil_char_boundary(text.len() - MAX_RESULT / 3);
    let left_out = end - start;
    format!(
        "{}\n\n[… {left_out} bytes left out …]\n\n{}",
        &text[..start],
        &text[end..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk() -> Talk {
        Talk::new(SessionAgent::Codex, "id".into(), "/w".into(), None)
    }

    fn line(said: Said) -> Line {
        let at = "2026-12-26T07:00:00.000Z".to_string();
        Line { said, at }
    }

    fn call(id: &str) -> Line {
        line(Said::Call {
            id: id.into(),
            name: "Bash".into(),
            input: json!({"command": id}),
        })
    }

    fn answer(id: &str) -> Line {
        line(Said::Answer {
            id: id.into(),
            text: "ok".into(),
            failed: false,
        })
    }

    /// A call by the name that the agent gave it, see [`call`].
    fn kinds(rows: &[Value]) -> Vec<String> {
        let blocks = rows.iter().map(|row| &row["message"]["content"][0]);
        let calls: Vec<&Value> = blocks.filter(|b| b["type"] == "tool_use").collect();
        let kind = |row: &Value| match &row["message"]["content"] {
            Value::String(text) => text.clone(),
            blocks => {
                let block = &blocks[0];
                let asked = calls.iter().find(|call| call["id"] == block["tool_use_id"]);
                let what = [
                    &block["text"],
                    &block["input"]["command"],
                    asked.map_or(&Value::Null, |call| &call["input"]["command"]),
                ];
                let what = what.into_iter().find_map(Value::as_str).unwrap_or_default();
                format!("{} {what}", block["type"].as_str().unwrap_or_default())
            }
        };
        rows.iter().map(kind).collect()
    }

    #[test]
    fn claudes_api_takes_every_call() {
        let mut ids = Vec::new();
        // The second conversation of the same agent counts from the start again.
        for mut talk in [talk(), talk()] {
            for (id, name, input) in [
                ("step-1-0", "mcp__my server.v2__get", Value::Null),
                ("", "", json!("text")),
                ("", "x", json!({"a": 1})),
            ] {
                let (id, name) = (id.to_string(), name.to_string());
                let asks = Said::Call {
                    id: id.clone(),
                    name,
                    input,
                };
                let mut rows = talk.take(line(asks));
                rows.extend(talk.take(answer(&id)));
                let (asked, got) = (
                    &rows[0]["message"]["content"][0],
                    &rows[1]["message"]["content"][0],
                );
                assert_eq!(asked["id"], got["tool_use_id"]);
                assert!(asked["input"].is_object());
                let name = asked["name"].as_str().unwrap();
                assert!(!name.is_empty() && tool_name(name) == name);
                ids.push(asked["id"].as_str().unwrap().to_string());
            }
        }
        assert!(
            ids.iter()
                .all(|id| id.starts_with("toolu_") && id.len() < 64)
        );
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 6);
        assert_eq!(
            tool_name("mcp__my server.v2__get"),
            "mcp__my_server_v2__get"
        );
        assert_eq!(tool_name(&"x".repeat(200)).len(), MAX_TOOL_NAME);
        assert_eq!(tool_input(json!("text")), json!({"input": "text"}));
    }

    #[test]
    fn an_answer_stands_right_after_its_call() {
        let mut talk = talk();
        let said = [
            line(Said::Prompt("go".into())),
            call("a"),
            call("b"),
            line(Said::Text("while it runs".into())),
            call("c"),
            answer("b"),
            answer("nobody asked"),
            answer("a"),
            answer("c"),
        ];
        let rows: Vec<Value> = said.into_iter().flat_map(|one| talk.take(one)).collect();
        assert_eq!(
            kinds(&rows),
            [
                "go",
                "tool_use a",
                "tool_use b",
                "tool_result b",
                "tool_result a",
                "text while it runs",
                "tool_use c",
                "tool_result c"
            ]
        );
        // Made together, so they are one message.
        assert_eq!(rows[1]["message"]["id"], rows[2]["message"]["id"]);
        assert_ne!(rows[2]["message"]["id"], rows[6]["message"]["id"]);
        // One unbroken chain.
        assert_eq!(rows[0]["parentUuid"], Value::Null);
        for pair in rows.windows(2) {
            assert_eq!(pair[1]["parentUuid"], pair[0]["uuid"]);
        }
    }

    #[test]
    fn a_turn_that_ends_leaves_no_call_open() {
        let mut talk = talk();
        let mut rows = talk.take(call("a"));
        rows.extend(talk.take(line(Said::Stopped)));
        let stopped = "text [Request interrupted by user]";
        assert_eq!(kinds(&rows), ["tool_use a", "tool_result a", stopped]);
        assert_eq!(rows[1]["message"]["content"][0]["is_error"], true);
        assert!(talk.close("").is_empty());
    }

    #[test]
    fn a_long_answer_keeps_its_two_ends() {
        let long = format!("start{}end", "ư".repeat(MAX_RESULT));
        let short = shortened(&long);
        assert!(short.starts_with("start") && short.ends_with("end"));
        assert!(short.len() < MAX_RESULT + 100);
        assert_eq!(shortened("short"), "short");
    }
}
