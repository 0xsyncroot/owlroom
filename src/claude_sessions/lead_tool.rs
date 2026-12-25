//! The one tool Owlroom gives to Claude: opening another session.
//!
//! Only the MCP messages; the caller checks who is asking and opens the
//! session. Everything after that is Claude Code's own work.

use serde_json::{Value, json};

pub const SERVER: &str = "owlroom-lead";
pub const TOOL: &str = "open_session";

/// A name is a tab's title and an address, a task the first prompt.
const MAX_NAME_CHARS: usize = 60;
const MAX_TASK_BYTES: usize = 100_000;

#[derive(Debug, PartialEq)]
pub enum Step {
    /// Send this back.
    Reply(Value),
    /// A notification: nothing to send.
    Nothing,
    /// Open the session, then send [`opened`].
    Open {
        id: Value,
        name: String,
        task: String,
    },
}

/// What to do with one message of the session that others know by `name`.
pub fn step(message: &Value, name: impl FnOnce() -> Option<String>) -> Step {
    let Some(id) = message.get("id").filter(|id| !id.is_null()).cloned() else {
        return Step::Nothing;
    };
    let params = &message["params"];
    match message["method"].as_str() {
        Some("initialize") => Step::Reply(result(
            id,
            json!({
                "protocolVersion": params["protocolVersion"],
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") },
            }),
        )),
        Some("ping") => Step::Reply(result(id, json!({}))),
        Some("tools/list") => {
            Step::Reply(result(id, json!({ "tools": [tool(name().as_deref())] })))
        }
        Some("tools/call") => call(id, params),
        _ => Step::Reply(error(id, -32601, "Method not found")),
    }
}

/// The answer to [`Step::Open`]: the new session's name, or why there is none.
pub fn opened(id: Value, outcome: Result<&str, &str>) -> Value {
    match outcome {
        Ok(name) => said(id, &format!("Opened. Its name is \"{name}\"."), false),
        Err(why) => said(id, &format!("Not opened: {why}"), true),
    }
}

fn call(id: Value, params: &Value) -> Step {
    if params["name"] != TOOL {
        return Step::Reply(error(id, -32602, "Unknown tool"));
    }
    let given = |key: &str| {
        params["arguments"][key]
            .as_str()
            .map(str::trim)
            .unwrap_or("")
    };
    let (asked, task) = (given("name"), given("task"));
    let name = super::clean_name(asked, MAX_NAME_CHARS);
    let problem = if name.is_empty() || task.is_empty() {
        "name and task are both needed"
    } else if asked.chars().count() > MAX_NAME_CHARS || asked.chars().any(char::is_control) {
        "the name has to be one line of at most 60 characters"
    } else if name.starts_with('-') {
        "the name can't begin with \"-\""
    } else if task.len() > MAX_TASK_BYTES {
        "the task is too long; put it into a file and name the file"
    } else {
        return Step::Open {
            id,
            name,
            task: task.into(),
        };
    };
    Step::Reply(opened(id, Err(problem)))
}

/// Facts only: how to work is Claude's decision. People ask for "sessions" and
/// mean the rows they see, which subagents are not.
fn tool(name: Option<&str>) -> Value {
    let name = name.map_or("Sessions".to_string(), |name| {
        format!("Your name is \"{name}\"; sessions")
    });
    json!({
        "name": TOOL,
        "description": format!(
            "Opens a new Claude Code session in this workspace. This is what people mean when \
             they ask you to open sessions or to be the lead of some: each one is a row below \
             yours in their sidebar that they can open, read and write to. Subagents and \
             teammates are not shown there. It knows only `task`. \
             {name} reach each other with SendMessage. \
             `+Name` in your text notifies that person; their reply arrives as a message."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Short name, shown to people and used with SendMessage" },
                "task": { "type": "string", "description": "The first prompt of the new session" },
            },
            "required": ["name", "task"],
        },
        "_meta": { "anthropic/alwaysLoad": true },
    })
}

fn said(id: Value, text: &str, is_error: bool) -> Value {
    result(
        id,
        json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }),
    )
}

fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(method: &str, params: Value) -> Step {
        step(
            &json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }),
            || Some("Lead 2".into()),
        )
    }

    fn reply(step: Step) -> Value {
        match step {
            Step::Reply(value) => value,
            other => panic!("{other:?}"),
        }
    }

    fn open(name: &str, task: &str) -> Step {
        ask(
            "tools/call",
            json!({ "name": TOOL, "arguments": { "name": name, "task": task } }),
        )
    }

    #[test]
    fn introduces_itself_with_one_tool_that_names_the_lead() {
        let hello = reply(ask(
            "initialize",
            json!({ "protocolVersion": "2025-06-18" }),
        ));
        assert_eq!(hello["id"], 7);
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        let listed = reply(ask("tools/list", json!({})));
        let tools = listed["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert!(
            tools[0]["description"]
                .as_str()
                .unwrap()
                .contains("Your name is \"Lead 2\"")
        );
    }

    #[test]
    fn asks_to_open_what_claude_wrote() {
        let task = "Check  the refund rules.\n\nReport to \"Lead 2\".";
        assert_eq!(
            open(" Analysis ", task),
            Step::Open {
                id: json!(7),
                name: "Analysis".into(),
                task: task.into()
            }
        );
        let done = opened(json!(7), Ok("Analysis 2"));
        assert_eq!(
            done["result"]["content"][0]["text"],
            "Opened. Its name is \"Analysis 2\"."
        );
        assert_eq!(
            opened(json!(7), Err("no memory left"))["result"]["isError"],
            true
        );
    }

    #[test]
    fn a_name_is_what_people_see() {
        let Step::Open { name, .. } = open("An\u{202e}aly\u{200b}sis", "x") else {
            panic!("refused");
        };
        assert_eq!(name, "Analysis");
    }

    #[test]
    fn tells_claude_what_is_wrong() {
        for (name, task) in [
            ("", "x"),
            ("x", " "),
            ("a\nb", "x"),
            ("\u{200b}", "x"),
            ("--resume", "x"),
            ("\u{202e}-p", "x"),
            (&*"n".repeat(61), "x"),
            ("x", &*"t".repeat(MAX_TASK_BYTES + 1)),
        ] {
            assert_eq!(reply(open(name, task))["result"]["isError"], true);
        }
        let other = ask("tools/call", json!({ "name": "rm", "arguments": {} }));
        assert_eq!(reply(other)["error"]["code"], -32602);
    }

    #[test]
    fn other_messages() {
        assert_eq!(
            reply(ask("server/discover", json!({})))["error"]["code"],
            -32601
        );
        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert_eq!(step(&note, || None), Step::Nothing);
        assert_eq!(
            reply(step(&json!({ "id": 1 }), || None))["error"]["code"],
            -32601
        );
    }
}
