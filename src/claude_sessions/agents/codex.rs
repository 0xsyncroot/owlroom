//! What Codex writes about a session: its rollout file, one JSON object per
//! line. The format is Codex's own and changes, so what is unknown is left
//! out.
//!
//! Since 0.171 its terminal writes what was said as `item_completed`. Other
//! clients of it still have an event of its own for each kind.

use std::{
    ffi::OsString,
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde_json::{Value, json};

use super::talk::{Limit, Line, Said};

/// Of one patch. More of them say little in a chat.
const MAX_EDITS: usize = 40;
const MAX_SCRIPT: usize = 4_000;
/// What Codex was told stands before the first message, in the first few.
const HEAD_LINES: usize = 20;

#[derive(Default, Clone)]
pub(super) struct Reader {
    pub model: Option<String>,
    pub effort: Option<String>,
    /// When the windows end that are used up, in seconds.
    used_up: Option<i64>,
    /// Calls that were read, so that a second line about one adds nothing.
    calls: Vec<String>,
}

impl Reader {
    pub(super) fn read(&mut self, row: &Value) -> Vec<Line> {
        let at = row["timestamp"].as_str().unwrap_or_default().to_string();
        let payload = &row["payload"];
        let said = match row["type"].as_str() {
            Some("turn_context") => {
                self.is_model(&payload["model"], &payload["effort"]);
                Vec::new()
            }
            Some("event_msg") => self.event(payload),
            Some("response_item") => self.item(payload),
            _ => Vec::new(),
        };
        let line = |said| Line {
            said,
            at: at.clone(),
        };
        said.into_iter().map(line).collect()
    }

    fn is_model(&mut self, name: &Value, effort: &Value) {
        let text = |value: &Value| value.as_str().map(str::to_string);
        self.model = text(name).or(self.model.take());
        self.effort = text(effort).or(self.effort.take());
    }

    fn event(&mut self, event: &Value) -> Vec<Said> {
        let text = |key: &str| event[key].as_str().unwrap_or_default().to_string();
        match event["type"].as_str().unwrap_or_default() {
            "user_message" => {
                let pictures = ["local_images", "images"].iter();
                let mut pictures = pictures.filter_map(|key| event[*key].as_array());
                let has_pictures = pictures.any(|all| !all.is_empty());
                prompt(text("message"), has_pictures)
            }
            "item_completed" => self.completed(&event["item"]),
            "agent_message" => vec![Said::Text(text("message"))],
            "thread_settings_applied" => {
                let settings = &event["thread_settings"];
                self.is_model(&settings["model"], &settings["reasoning_effort"]);
                Vec::new()
            }
            "token_count" => {
                self.windows(&event["rate_limits"]);
                Vec::new()
            }
            "patch_apply_end" => {
                let id = event["call_id"].as_str().unwrap_or_default();
                self.patch(id, event, event["success"] != false)
            }
            "mcp_tool_call_end" => {
                let id = event["call_id"].as_str().unwrap_or_default();
                self.mcp(id, &event["invocation"], &event["result"])
            }
            "task_complete" => {
                let duration_ms = event["duration_ms"].as_u64();
                let mut said = Vec::new();
                if event["error"].is_object() {
                    said.push(self.failed(&event["error"]));
                }
                said.push(Said::Over { duration_ms });
                said
            }
            "turn_aborted" => match event["error"].is_object() {
                true => vec![self.failed(&event["error"])],
                false => vec![Said::Stopped],
            },
            _ => Vec::new(),
        }
    }

    fn completed(&mut self, item: &Value) -> Vec<Said> {
        let id = item["id"].as_str().unwrap_or_default();
        let parts = || item["content"].as_array().into_iter().flatten();
        let words = |sep: &str| {
            let texts = parts().filter_map(|part| part["text"].as_str());
            texts.collect::<Vec<_>>().join(sep)
        };
        match item["type"].as_str().unwrap_or_default() {
            "UserMessage" => {
                let is_picture = |part: &Value| {
                    let kind = part["type"].as_str().unwrap_or_default();
                    kind.to_lowercase().contains("image")
                };
                prompt(words("\n"), parts().any(is_picture))
            }
            "AgentMessage" => vec![Said::Text(words(""))],
            "FileChange" => self.patch(id, item, item["status"] == "completed"),
            "McpToolCall" => self.mcp(id, item, &item["result"]),
            "Extension" if item["kind"] == "web.search" => {
                let input = json!({"query": item["query"]});
                let mut said = self.call(id.to_string(), Some(("WebSearch".into(), input)));
                if !said.is_empty() {
                    said.push(Said::Answer {
                        id: id.to_string(),
                        text: String::new(),
                        failed: false,
                    });
                }
                said
            }
            _ => Vec::new(),
        }
    }

    fn failed(&self, error: &Value) -> Said {
        let is_limit = error["codex_error_info"] == "usage_limit_exceeded";
        Said::Failed {
            why: match error["message"].as_str() {
                Some(why) if !why.trim().is_empty() => why.to_string(),
                _ => "Codex reported an error".to_string(),
            },
            limit: is_limit.then_some(Limit {
                until: self.used_up,
            }),
        }
    }

    fn windows(&mut self, limits: &Value) {
        if !limits.is_object() {
            return;
        }
        let windows = [&limits["primary"], &limits["secondary"]];
        let used_up = |w: &&&Value| w["used_percent"].as_f64().is_some_and(|used| used >= 100.0);
        let ends = windows.iter().filter(used_up);
        self.used_up = ends.filter_map(|w| w["resets_at"].as_i64()).max();
    }

    /// True for a call that was not read yet.
    fn is_new(&mut self, id: &str) -> bool {
        let is_new = !self.calls.iter().any(|call| call == id);
        if is_new {
            self.calls.push(id.to_string());
        }
        is_new
    }

    fn item(&mut self, item: &Value) -> Vec<Said> {
        let id = item["call_id"].as_str().unwrap_or_default().to_string();
        match item["type"].as_str().unwrap_or_default() {
            "custom_tool_call" => {
                let script = item["input"].as_str().unwrap_or_default();
                let call = match item["name"].as_str() {
                    Some("exec") => run_by(script),
                    // Its own event has the files.
                    Some("apply_patch") | None => None,
                    Some(name) => Some((name.to_string(), json!({ "input": script }))),
                };
                self.call(id, call)
            }
            "function_call" => {
                let input = item["arguments"].as_str().unwrap_or_default();
                let input: Value = serde_json::from_str(input).unwrap_or_default();
                self.call(id, function(item["name"].as_str(), input))
            }
            "local_shell_call" => {
                let command = command_of(&item["action"]["command"]);
                self.call(id, command.map(bash))
            }
            "custom_tool_call_output" | "function_call_output" => {
                let (text, failed) = output_of(&item["output"]);
                vec![Said::Answer { id, text, failed }]
            }
            _ => Vec::new(),
        }
    }

    fn call(&mut self, id: String, call: Option<(String, Value)>) -> Vec<Said> {
        let Some((name, input)) = call else {
            return Vec::new();
        };
        match self.is_new(&id) {
            true => vec![Said::Call { id, name, input }],
            false => Vec::new(),
        }
    }

    fn mcp(&mut self, id: &str, asked: &Value, result: &Value) -> Vec<Said> {
        let id = id.to_string();
        let name = |key: &str| asked[key].as_str().unwrap_or_default();
        let name = format!("mcp__{}__{}", name("server"), name("tool"));
        let mut said = self.call(id.clone(), Some((name, asked["arguments"].clone())));
        if !said.is_empty() {
            let answer = result.get("Ok").unwrap_or(result);
            let texts = answer["content"].as_array().into_iter().flatten();
            let texts: Vec<&str> = texts.filter_map(|part| part["text"].as_str()).collect();
            let error = result["Err"].as_str();
            said.push(Said::Answer {
                id,
                text: error.map_or_else(|| texts.join("\n"), str::to_string),
                failed: error.is_some() || answer["isError"] == true,
            });
        }
        said
    }

    /// The files of a patch, as Claude's own tools would have changed them.
    fn patch(&mut self, id: &str, event: &Value, done: bool) -> Vec<Said> {
        let answer = match done {
            true => event["stdout"].as_str(),
            false => event["stderr"].as_str(),
        };
        let mut calls = Vec::new();
        for (path, change) in event["changes"].as_object().into_iter().flatten() {
            let content = change["content"].as_str().unwrap_or_default();
            match change["type"].as_str().unwrap_or_default() {
                "add" => calls.push(("Write", json!({"file_path": path, "content": content}))),
                "delete" => calls.push(("Delete", json!({"file_path": path}))),
                _ => {
                    let diff = change["unified_diff"].as_str().unwrap_or_default();
                    for (old, new) in hunks(diff) {
                        let edit = json!({"file_path": path, "old_string": old, "new_string": new});
                        calls.push(("Edit", edit));
                    }
                }
            }
        }
        let mut said = Vec::new();
        for (n, (name, input)) in calls.into_iter().take(MAX_EDITS).enumerate() {
            let id = format!("{id}-{n}");
            said.extend(self.call(id.clone(), Some((name.to_string(), input))));
            said.push(Said::Answer {
                id,
                text: answer.unwrap_or_default().to_string(),
                failed: !done,
            });
        }
        said
    }
}

/// The folder where Codex keeps everything, for a process with `env`.
pub(super) fn home(env: &[(OsString, OsString)]) -> Option<PathBuf> {
    const KEY: &str = "CODEX_HOME";
    let set = env.iter().rev().find(|(key, _)| key == KEY);
    let set = set.map(|(_, dir)| dir.clone());
    set.or_else(|| std::env::var_os(KEY))
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(dirs::home_dir()?.join(".codex")))
}

/// The conversations that began since then with `told` in what Codex was told
/// at the start, and their files.
pub(super) fn begun_since(home: &Path, since: SystemTime, told: &str) -> Vec<(String, PathBuf)> {
    let since = chrono::DateTime::<chrono::Utc>::from(since);
    let read = |path: PathBuf| {
        let mut lines = BufReader::new(File::open(&path).ok()?).lines();
        let row: Value = serde_json::from_str(&lines.next()?.ok()?).ok()?;
        let about = &row["payload"];
        let began = chrono::DateTime::parse_from_rfc3339(about["timestamp"].as_str()?).ok()?;
        let mut head = lines.take(HEAD_LINES).map_while(Result::ok);
        let is_told = |line: &String| line.contains(r#""role":"developer""#) && line.contains(told);
        let is_it = began >= since && head.any(|line| is_told(&line));
        Some((about["id"].as_str().filter(|_| is_it)?.to_string(), path))
    };
    // One folder for each day, by the clock on the wall.
    let day = |days: i64| {
        let date = chrono::Local::now().date_naive() + chrono::Duration::days(days);
        let folder = home
            .join("sessions")
            .join(date.format("%Y/%m/%d").to_string());
        std::fs::read_dir(folder).into_iter().flatten().flatten()
    };
    let is_new = |path: &PathBuf| {
        let written = path.metadata().and_then(|about| about.modified());
        // The clock of the files may be a little behind.
        let slack = chrono::Duration::seconds(2);
        written.is_ok_and(|at| chrono::DateTime::<chrono::Utc>::from(at) + slack >= since)
    };
    let files = (-1..=1).flat_map(day).map(|file| file.path());
    files.filter(is_new).filter_map(read).collect()
}

fn prompt(words: String, has_pictures: bool) -> Vec<Said> {
    vec![Said::Prompt(
        match words.trim().is_empty() && has_pictures {
            true => "[Image]".to_string(),
            false => words,
        },
    )]
}

fn bash(command: String) -> (String, Value) {
    ("Bash".to_string(), json!({ "command": command }))
}

fn function(name: Option<&str>, input: Value) -> Option<(String, Value)> {
    match name? {
        "exec_command" | "shell" | "shell_command" | "container.exec" => {
            let command = ["cmd", "command"]
                .iter()
                .find_map(|key| command_of(&input[*key]));
            command.map(bash)
        }
        // Its plan, and keys for a command that runs already.
        "update_plan" | "write_stdin" | "apply_patch" => None,
        "view_image" => Some(("Read".into(), json!({"file_path": input["path"]}))),
        name => Some((name.to_string(), input)),
    }
}

/// `["bash", "-lc", "ls"]` or `ls`.
fn command_of(command: &Value) -> Option<String> {
    if let Some(text) = command.as_str() {
        return Some(text.to_string());
    }
    let parts: Vec<&str> = command
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    match parts.as_slice() {
        [_, "-lc" | "-c" | "-Command" | "/c" | "/C", script] => Some(script.to_string()),
        [] => None,
        parts => Some(parts.join(" ")),
    }
}

/// Newer models write a small script that calls their tools. The commands in
/// it say more than the script does.
fn run_by(script: &str) -> Option<(String, Value)> {
    let commands: Vec<String> = script
        .match_indices("cmd")
        .filter_map(|(at, key)| {
            let rest = script[at + key.len()..].trim_start_matches(['"', '\'']);
            in_quotes(rest.trim_start().strip_prefix(':')?.trim_start())
        })
        .collect();
    if !commands.is_empty() {
        return Some(bash(commands.join("\n")));
    }
    let only = |tool: &str| script.contains(&format!("tools.{tool}"));
    // Each of these has a line of its own, or says nothing to a person.
    if ["apply_patch", "update_plan", "write_stdin", "mcp__", "web"]
        .into_iter()
        .any(only)
    {
        return None;
    }
    let end = script.floor_char_boundary(MAX_SCRIPT);
    Some(("Script".into(), json!({"command": script[..end].trim()})))
}

/// The JavaScript string that `text` begins with.
fn in_quotes(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let quote = chars.next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let mut inside = String::new();
    while let Some(c) = chars.next() {
        match c {
            c if c == quote => return Some(inside),
            '\\' => match chars.next()? {
                'n' => inside.push('\n'),
                't' => inside.push('\t'),
                'r' => {}
                '\n' => {}
                other => inside.push(other),
            },
            c => inside.push(c),
        }
    }
    None
}

/// What a tool printed, without what Codex says about the call.
fn output_of(output: &Value) -> (String, bool) {
    let text = match output {
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let texts = parts.iter().filter_map(|part| part["text"].as_str());
            texts.collect::<Vec<_>>().join("")
        }
        other => other["content"].as_str().unwrap_or_default().to_string(),
    };
    let about = |text: &str| text.starts_with("Script ") || text.starts_with("Chunk ID:");
    let is_about = about(&text) || text.starts_with("Exit code:") || text.starts_with("Wall time");
    let (head, rest) = match text.split_once("Output:\n") {
        Some((head, rest)) if is_about => (head, rest),
        _ => ("", &*text),
    };
    let code = ["exited with code ", "Exit code: "]
        .iter()
        .find_map(|says| head.split_once(says))
        .map(|(_, code)| !code.trim_start().starts_with('0'));
    let failed = head.starts_with("Script failed") || code.unwrap_or(false);
    // A script may give back all that it knows of a command.
    if let Ok(known) = serde_json::from_str::<Value>(rest.trim())
        && let Some(printed) = known["output"].as_str()
    {
        let code = known["exit_code"].as_i64().unwrap_or(0);
        return (printed.to_string(), failed || code != 0);
    }
    (rest.to_string(), failed)
}

/// What each part of a diff replaced, and with what.
fn hunks(diff: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = Vec::new();
    for line in diff.lines() {
        if line.starts_with("@@") {
            all.push(Default::default());
            continue;
        }
        let Some((old, new)) = all.last_mut() else {
            continue;
        };
        let add = |to: &mut String, text: &str| {
            to.push_str(text);
            to.push('\n');
        };
        match line.split_at_checked(1) {
            Some(("-", text)) => add(old, text),
            Some(("+", text)) => add(new, text),
            Some((" ", text)) => {
                add(old, text);
                add(new, text);
            }
            None => {
                add(old, "");
                add(new, "");
            }
            _ => {}
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Codex 0.180 wrote it, shortened.
    const ROLLOUT: &str = include_str!("testdata/codex.jsonl");

    fn read(rows: &str) -> (Reader, Vec<Said>) {
        let mut reader = Reader::default();
        let rows = rows.lines().map(|row| serde_json::from_str(row).unwrap());
        let said = rows.flat_map(|row: Value| reader.read(&row));
        let said = said.collect::<Vec<_>>().into_iter().map(|line| line.said);
        let said = said.collect();
        (reader, said)
    }

    #[test]
    fn a_real_turn_is_read() {
        let (reader, said) = read(ROLLOUT);
        assert_eq!(reader.model.as_deref(), Some("gpt-6.3-astra"));
        let [
            Said::Prompt(prompt),
            Said::Text(_),
            Said::Call { id, name, input },
            Said::Answer {
                id: first,
                text,
                failed: false,
            },
            Said::Call { input: second, .. },
            Said::Answer { text: printed, .. },
            Said::Text(last),
            Said::Over {
                duration_ms: Some(8802),
            },
        ] = &*said
        else {
            panic!("{said:?}");
        };
        assert!(prompt.starts_with("Do what we were about to do"));
        assert_eq!((id, name.as_str()), (first, "Bash"));
        assert_eq!(input["command"], "head -n 3 README.md");
        assert_eq!(text, "# Demo\n");
        let command = "printf 'second line\\n' >> README.md && cat -n README.md";
        assert_eq!(second["command"], command);
        assert_eq!(printed, "     1\t# Demo\n     2\tsecond line\n");
        assert!(last.contains("HERON-42"));
    }

    fn event(payload: Value) -> String {
        json!({"timestamp": "t", "type": "event_msg", "payload": payload}).to_string()
    }

    #[test]
    fn a_patch_shows_the_files_that_it_changed() {
        let diff = "--- a\n+++ b\n@@ -1,2 +1,2 @@\n one\n-two\n+2\n@@ -9 +9,2 @@\n nine\n+ten\n";
        let (_, said) = read(&event(json!({
            "type": "patch_apply_end", "call_id": "c", "success": true, "stdout": "Done",
            "stderr": "", "changes": {
                "/w/a.rs": {"type": "update", "unified_diff": diff, "move_path": null},
                "/w/b.rs": {"type": "add", "content": "new"},
            }
        })));
        let calls: Vec<_> = said
            .iter()
            .filter_map(|said| match said {
                Said::Call { name, input, .. } => Some((name.as_str(), input.clone())),
                _ => None,
            })
            .collect();
        let edit = |old: &str, new: &str| {
            let input = json!({"file_path": "/w/a.rs", "old_string": old, "new_string": new});
            ("Edit", input)
        };
        let write = json!({"file_path": "/w/b.rs", "content": "new"});
        assert_eq!(
            calls,
            [
                edit("one\ntwo\n", "one\n2\n"),
                edit("nine\n", "nine\nten\n"),
                ("Write", write)
            ]
        );
        assert_eq!(said.len(), 6);
    }

    /// As the terminal of 0.180 writes them.
    #[test]
    fn completed_items_are_read() {
        let item = |item: Value| event(json!({"type": "item_completed", "item": item}));
        let rows = [
            item(json!({"type": "UserMessage", "id": "u", "content": [
                {"type": "text", "text": "Fix it", "text_elements": []}]})),
            item(
                json!({"type": "AgentMessage", "id": "m", "phase": "commentary",
                "content": [{"type": "Text", "text": "On it."}]}),
            ),
            item(
                json!({"type": "FileChange", "id": "f", "status": "completed",
                "changes": {"/w/a": {"type": "add", "content": "x"}}, "stdout": "ok"}),
            ),
            item(
                json!({"type": "McpToolCall", "id": "t", "server": "s", "tool": "find",
                "arguments": {"q": 1}, "result": {"content": [{"type": "text", "text": "2"}]}}),
            ),
            item(json!({"type": "Reasoning", "id": "r"})),
        ];
        let (_, said) = read(&rows.join("\n"));
        let [
            Said::Prompt(asked),
            Said::Text(text),
            Said::Call { name: write, .. },
            Said::Answer { failed: false, .. },
            Said::Call { name: tool, .. },
            Said::Answer { text: found, .. },
        ] = &*said
        else {
            panic!("{said:?}");
        };
        assert_eq!([&**asked, &**text], ["Fix it", "On it."]);
        assert_eq!(
            [&**write, &**tool, &**found],
            ["Write", "mcp__s__find", "2"]
        );
    }

    #[test]
    fn a_new_conversation_is_found_without_a_hook() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("codex");
        let today = chrono::Local::now().format("sessions/%Y/%m/%d").to_string();
        std::fs::create_dir_all(home.join(&today)).unwrap();
        let since = SystemTime::now();
        let begun = |id: &str, role: &str, told: &str, minutes: i64| {
            let at = chrono::Utc::now() + chrono::Duration::minutes(minutes);
            let about = json!({"id": id, "cwd": "/w", "timestamp": at.to_rfc3339()});
            let row = json!({"type": "session_meta", "payload": about});
            let content = json!([{"type": "input_text", "text": told}]);
            let told = json!({"type": "message", "role": role, "content": content});
            let told = json!({"type": "response_item", "payload": told});
            let path = home.join(&today).join(format!("rollout-{id}.jsonl"));
            std::fs::write(path, format!("{row}\n{{}}\n{told}\n")).unwrap();
        };
        let ours = "read /c/0b5c/handover.md first";
        begun("resumed", "developer", ours, -5);
        // The person's own Codex in the same folder.
        begun("theirs", "developer", "be kind", 1);
        begun("asks about it", "user", ours, 1);
        begun("ours", "developer", ours, 1);
        let found = begun_since(&home, since, "0b5c");
        let ids: Vec<_> = found.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["ours"]);
    }

    #[test]
    fn a_used_up_limit_says_until_when() {
        let windows = json!({"type": "token_count", "rate_limits": {
            "primary": {"used_percent": 100.0, "resets_at": 200},
            "secondary": {"used_percent": 40.0, "resets_at": 900},
        }});
        let over = |info: &str| {
            let error = json!({"message": "Not now", "codex_error_info": info});
            event(json!({"type": "task_complete", "error": error}))
        };
        let limit = |info: &str| {
            let (_, said) = read(&format!("{}\n{}", event(windows.clone()), over(info)));
            match &said[0] {
                Said::Failed { limit, .. } => *limit,
                other => panic!("{other:?}"),
            }
        };
        let until = Some(200);
        assert_eq!(limit("usage_limit_exceeded"), Some(Limit { until }));
        // Too many requests in one moment pass by themselves.
        assert_eq!(limit("rate_limit_exceeded"), None);
    }

    #[test]
    fn older_ways_to_call_a_tool_are_read_too() {
        let item = |payload: Value| {
            json!({"timestamp": "t", "type": "response_item", "payload": payload}).to_string()
        };
        let args = json!({"command": ["bash", "-lc", "ls"]}).to_string();
        let printed = "Chunk ID: 1\nProcess exited with code 2\nOutput:\nno such file\n";
        let rows = [
            item(
                json!({"type": "function_call", "name": "shell", "call_id": "a",
                "arguments": args}),
            ),
            item(json!({"type": "function_call_output", "call_id": "a", "output": printed})),
            item(
                json!({"type": "function_call", "name": "update_plan", "call_id": "b",
                "arguments": "{}"}),
            ),
        ];
        let (_, said) = read(&rows.join("\n"));
        assert_eq!(said.len(), 2);
        assert!(matches!(&said[0], Said::Call { input, .. } if input["command"] == "ls"));
        let answer = Said::Answer {
            id: "a".into(),
            text: "no such file\n".into(),
            failed: true,
        };
        assert_eq!(said[1], answer);
    }
}
