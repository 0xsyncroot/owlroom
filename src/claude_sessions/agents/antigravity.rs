//! What Antigravity writes about a session, and what its hooks say.
//!
//! Its transcript has one JSON object per step. The answer to a tool call
//! does not name the call: answers come in the order of the calls.

use std::collections::VecDeque;
#[cfg(feature = "native-pty")]
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde_json::{Value, json};

use super::super::hook::HookEvent;
use super::talk::{Limit, Line, Said};

/// It reads what it was told to before it answers the first message.
#[cfg(feature = "native-pty")]
const HEAD_LINES: usize = 12;

#[derive(Default, Clone)]
pub(super) struct Reader {
    pub model: Option<String>,
    open: VecDeque<String>,
}

impl Reader {
    pub(super) fn read(&mut self, row: &Value) -> Vec<Line> {
        let at = row["created_at"].as_str().unwrap_or_default();
        let content = row["content"].as_str().unwrap_or_default();
        let said = match (row["source"].as_str(), row["type"].as_str()) {
            (_, Some("USER_INPUT")) => {
                self.open.clear();
                let words = between(content, "<USER_REQUEST>", "</USER_REQUEST>");
                words.map(|words| vec![Said::Prompt(words.trim().to_string())])
            }
            (Some("MODEL"), Some("PLANNER_RESPONSE")) => Some(self.response(row, content)),
            (Some("MODEL"), Some(_)) => self.open.pop_front().map(|id| {
                let (text, failed) = answer(content, row["status"].as_str());
                vec![Said::Answer { id, text, failed }]
            }),
            _ => None,
        };
        let line = |said| Line {
            said,
            at: at.to_string(),
        };
        said.into_iter().flatten().map(line).collect()
    }

    fn response(&mut self, row: &Value, content: &str) -> Vec<Said> {
        let model = row["model"].as_str().map(str::to_string);
        self.model = model.or(self.model.take());
        let mut said = Vec::new();
        if !content.trim().is_empty() {
            said.push(Said::Text(content.to_string()));
        }
        // Whatever was open before has no answer any more.
        self.open.clear();
        let step = row["step_index"].as_u64().unwrap_or_default();
        let calls = row["tool_calls"].as_array().into_iter().flatten();
        for (n, call) in calls.enumerate() {
            let id = format!("step-{step}-{n}");
            let (name, input) = tool(call["name"].as_str().unwrap_or_default(), &call["args"]);
            self.open.push_back(id.clone());
            said.push(Said::Call { id, name, input });
        }
        said
    }
}

/// Its tools by the names of Claude's, where these do the same.
fn tool(name: &str, args: &Value) -> (String, Value) {
    let args: serde_json::Map<String, Value> = args
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.clone(), unpacked(value)))
        .collect();
    let first = |keys: &[&str]| {
        let found = keys.iter().find_map(|key| args.get(*key));
        found.cloned().unwrap_or(json!(""))
    };
    let path = || first(&["Path", "AbsolutePath", "TargetFile", "DirectoryPath"]);
    let known = match name {
        "run_command" => {
            let mut input = json!({"command": first(&["CommandLine"])});
            if let Some(about) = args.get("toolSummary").filter(|about| about.is_string()) {
                input["description"] = about.clone();
            }
            Some(("Bash", input))
        }
        "read_file" | "view_file" => Some(("Read", json!({"file_path": path()}))),
        "edit_file" | "replace_file_content" => {
            let edit = json!({
                "file_path": path(),
                "old_string": first(&["Target", "TargetContent"]),
                "new_string": first(&["Replacement", "ReplacementContent"]),
            });
            Some(("Edit", edit))
        }
        "write_file" | "create_file" | "write_to_file" => {
            let content = first(&["Content", "CodeContent"]);
            Some(("Write", json!({"file_path": path(), "content": content})))
        }
        "grep_search" => Some(("Grep", json!({"pattern": first(&["Query", "Pattern"])}))),
        _ => None,
    };
    match known {
        Some((name, input)) => (name.to_string(), input),
        None if name.is_empty() => ("Tool".into(), Value::Object(args)),
        None => (name.to_string(), Value::Object(args)),
    }
}

/// Each argument is a text that holds JSON.
fn unpacked(value: &Value) -> Value {
    let inside = value
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok());
    inside.unwrap_or_else(|| value.clone())
}

fn answer(content: &str, status: Option<&str>) -> (String, bool) {
    let mut rest = content;
    for about in ["Created At: ", "Completed At: "] {
        if rest.starts_with(about) {
            rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
        }
    }
    let mut failed = status.is_some_and(|status| status.contains("ERROR"));
    if let Some(ended) = rest.strip_prefix("Command exited with code ") {
        failed |= !ended.starts_with("0.") && !ended.starts_with("0\n");
        if let Some((_, printed)) = ended.split_once("Command output:\n") {
            rest = printed;
        }
    }
    (rest.replace("\r\n", "\n"), failed)
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(start)?;
    Some(rest.split_once(end).map_or(rest, |(inside, _)| inside))
}

/// What a hook of Antigravity says, in the words of Claude's hooks. `None`
/// while something still runs in the background: another note comes then.
pub(in super::super) fn hook(input: &Value) -> Option<HookEvent> {
    let text = |key: &str| {
        let text = input[key].as_str().filter(|text| !text.is_empty());
        text.map(str::to_string)
    };
    let error = text("error");
    let event = match input["hookEventName"].as_str()? {
        "Stop" => match input["terminationReason"].as_str() {
            Some("USER_CANCELED") => "Interrupt",
            _ if error.is_some() => "StopFailure",
            _ if input["fullyIdle"] == false => return None,
            _ => "Stop",
        },
        event => event,
    };
    Some(HookEvent {
        event: event.to_string(),
        claude_session_id: text("conversationId"),
        transcript_path: text("transcriptPath"),
        model: text("modelName"),
        error,
        // Helpers have a conversation of their own.
        subagent: input["rootConversationId"]
            .as_str()
            .is_some_and(|root| !root.is_empty() && input["conversationId"] != *root),
        ..HookEvent::default()
    })
}

/// The line for a turn that ended in an error.
pub(super) fn failed(why: &str) -> Said {
    let small = why.to_lowercase();
    let is_limit = small.contains("quota") && !small.contains("per minute");
    Said::Failed {
        why: why.trim().to_string(),
        // The words have no time that can be relied on.
        limit: is_limit.then_some(Limit { until: None }),
    }
}

/// The folder where Antigravity keeps its conversations.
#[cfg(feature = "native-pty")]
pub(super) fn home() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join(".gemini").join("antigravity-cli"))
}

/// The conversations that began since then with a look at `told` in their
/// first steps, and their files.
#[cfg(feature = "native-pty")]
pub(super) fn begun_since(home: &Path, since: SystemTime, told: &str) -> Vec<(String, PathBuf)> {
    // It writes down full seconds.
    let since = chrono::DateTime::<chrono::Utc>::from(since) - chrono::Duration::seconds(1);
    let read = |folder: PathBuf| {
        let path = folder.join(".system_generated/logs/transcript.jsonl");
        let written = path.metadata().and_then(|about| about.modified()).ok()?;
        if chrono::DateTime::<chrono::Utc>::from(written) < since {
            return None;
        }
        let mut head = BufReader::new(File::open(&path).ok()?).lines();
        let row: Value = serde_json::from_str(&head.next()?.ok()?).ok()?;
        let began = chrono::DateTime::parse_from_rfc3339(row["created_at"].as_str()?).ok()?;
        let mut head = head.take(HEAD_LINES).map_while(Result::ok);
        let is_it = began >= since && head.any(|line| line.contains(told));
        let id = folder.file_name()?.to_str()?.to_string();
        is_it.then_some((id, path))
    };
    let all = std::fs::read_dir(home.join("brain"))
        .into_iter()
        .flatten()
        .flatten();
    all.filter_map(|folder| read(folder.path())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Antigravity 1.5 wrote it, shortened.
    const TRANSCRIPT: &str = include_str!("testdata/antigravity.jsonl");

    #[test]
    fn a_real_turn_is_read() {
        let mut reader = Reader::default();
        let rows = TRANSCRIPT
            .lines()
            .map(|row| serde_json::from_str(row).unwrap());
        let said = rows
            .flat_map(|row: Value| reader.read(&row))
            .map(|line| line.said);
        let said: Vec<Said> = said.collect::<Vec<_>>();
        let [
            Said::Prompt(prompt),
            Said::Call {
                name: run, input, ..
            },
            Said::Answer {
                text,
                failed: false,
                ..
            },
            Said::Call { name: read, .. },
            Said::Answer { .. },
            Said::Call {
                id,
                name: edit,
                input: change,
            },
            Said::Answer { id: answered, .. },
            Said::Text(last),
        ] = &*said
        else {
            panic!("{said:?}");
        };
        assert_eq!(
            prompt,
            "Do what is not done yet, then tell me the code word."
        );
        assert_eq!([&**run, &**read, &**edit], ["Bash", "Read", "Edit"]);
        assert_eq!(input["description"], "List workspace directories");
        assert!(text.starts_with("/w:\ntotal"), "{text}");
        let expected = json!({"file_path": "/w/README.md", "old_string": "# Demo",
            "new_string": "# Demo\nsecond line"});
        assert_eq!((change, id), (&expected, answered));
        assert!(last.contains("HERON-42"));
        assert_eq!(reader.model.as_deref(), Some("gemini-4-neon-high"));
    }

    #[cfg(feature = "native-pty")]
    #[test]
    fn a_new_conversation_is_found_without_a_hook() {
        let dir = tempfile::tempdir().unwrap();
        let since = SystemTime::now();
        let begun = |id: &str, seconds: i64, reads: &str| {
            let logs = dir
                .path()
                .join("brain")
                .join(id)
                .join(".system_generated/logs");
            std::fs::create_dir_all(&logs).unwrap();
            let at = chrono::Utc::now() + chrono::Duration::seconds(seconds);
            let asked = json!({"created_at": at.to_rfc3339(), "type": "USER_INPUT"});
            let read = json!({"tool_calls": [{"name": "read_file", "args": {"Path": reads}}]});
            std::fs::write(logs.join("transcript.jsonl"), format!("{asked}\n{read}\n")).unwrap();
        };
        begun("before", -60, "/c/0b5c/handover.md");
        begun("theirs", 1, "/w/README.md");
        begun("ours", 1, "/c/0b5c/handover.md");
        let found = begun_since(dir.path(), since, "0b5c");
        let ids: Vec<_> = found.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["ours"]);
    }

    #[test]
    fn a_command_that_fails_is_told_apart() {
        let printed = "Created At: x\nCompleted At: y\nCommand exited with code 127.\n\nCommand output:\nnope\r\n";
        assert_eq!(answer(printed, Some("DONE")), ("nope\n".into(), true));
        assert_eq!(answer("fine", Some("DONE")), ("fine".into(), false));
    }

    #[test]
    fn its_hooks_speak_as_claudes() {
        let said = |name: &str, more: Value| {
            let mut input = json!({"hookEventName": name, "conversationId": "c",
                "rootConversationId": "c", "transcriptPath": "/t.jsonl",
                "lastUserInput": "go", "modelName": "gemini"});
            for (key, value) in more.as_object().unwrap() {
                input[key] = value.clone();
            }
            hook(&input)
        };
        let began = said("SessionStart", json!({})).unwrap();
        assert_eq!(began.transcript_path.as_deref(), Some("/t.jsonl"));
        let end = |more| said("Stop", more).map(|event| event.event);
        let idle = json!({"terminationReason": "NO_TOOL_CALL", "fullyIdle": true, "error": ""});
        assert_eq!(end(idle).as_deref(), Some("Stop"));
        let stopped = json!({"terminationReason": "USER_CANCELED", "error": ""});
        assert_eq!(end(stopped).as_deref(), Some("Interrupt"));
        let error = json!({"terminationReason": "ERROR", "error": "Quota reached"});
        assert_eq!(end(error).as_deref(), Some("StopFailure"));
        let busy = json!({"terminationReason": "NO_TOOL_CALL", "fullyIdle": false});
        assert_eq!(end(busy), None);
        assert!(
            said("Stop", json!({"conversationId": "d"}))
                .unwrap()
                .subagent
        );
    }

    #[test]
    fn only_a_used_up_quota_is_a_limit() {
        let is_limit = |why: &str| match failed(why) {
            Said::Failed { limit, .. } => limit.is_some(),
            _ => false,
        };
        assert!(is_limit("Individual quota reached. Resets in 3h"));
        assert!(!is_limit("Quota exceeded: requests per minute"));
        assert!(!is_limit("The model is overloaded"));
    }
}
