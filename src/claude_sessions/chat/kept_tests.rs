use super::*;
use serde_json::json;
use std::io::Write;

const BEGAN_MS: i64 = 1_700_000_000_000;

struct Talk {
    dir: tempfile::TempDir,
    at_ms: i64,
}

impl Talk {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            at_ms: BEGAN_MS,
        }
    }

    fn write(&self, name: &str, row: &Value) {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = std::fs::File::options()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        writeln!(file, "{row}").unwrap();
    }

    fn row(&mut self, mut row: Value) -> &mut Self {
        self.at_ms += 1000;
        let at = chrono::DateTime::from_timestamp_millis(self.at_ms).unwrap();
        row["timestamp"] = json!(at.to_rfc3339());
        self.write("one.jsonl", &row);
        self
    }

    fn tool(&mut self, name: &str, input: Value) -> &mut Self {
        let block = json!({"type": "tool_use", "id": name, "name": name, "input": input});
        self.row(json!({"type": "assistant", "message": {"content": [block]}}));
        let block = json!({"type": "tool_result", "tool_use_id": name, "content": "ok"});
        self.row(json!({"type": "user", "cwd": "/w", "message": {"content": [block]}}))
    }

    fn says(&mut self, text: &str) -> &mut Self {
        self.row(json!({"type": "user", "message": {"content": text}}))
    }

    fn skill(&mut self, name: &str, text: &str) -> &mut Self {
        let folder = self.dir.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("SKILL.md"), text).unwrap();
        self.says(&format!("{SKILL_FOLDER} {}\n\nDo it.", folder.display()))
    }

    fn kept(&self) -> Kept {
        let of = Shown {
            path: Transcript::at(&self.dir.path().join("one.jsonl")),
            until: None,
        };
        read(of, BEGAN_MS).unwrap()
    }

    fn lost(&self) -> Option<String> {
        self.kept().lost
    }
}

#[test]
fn ordinary_work_leaves_nothing_in_the_process() {
    let mut talk = Talk::new();
    talk.says("Fix it")
        .tool("Read", json!({"file_path": "a"}))
        .tool("Bash", json!({"command": "make"}))
        .tool("Write", json!({"file_path": "b"}))
        .tool("Agent", json!({"prompt": "look"}))
        .tool("mcp__owlroom-lead__open_session", json!({}))
        .tool("mcp__codegraph__explore", json!({}))
        .tool("mcp__plugin_tools_context7__query-docs", json!({}))
        .says("<command-name>/compact</command-name>")
        .says("<command-message>tidy</command-message>\n<command-name>/tidy</command-name>")
        .skill("tidy", "---\nname: tidy\n---\nhooks: none");
    let kept = talk.kept();
    assert_eq!(kept.lost, None);
    // From the call to its result.
    assert_eq!(kept.commands, [(BEGAN_MS + 4000, BEGAN_MS + 5000)]);
    assert_eq!(kept.folder.as_deref(), Some("/w"));
}

#[test]
fn what_only_the_process_knows_is_found() {
    type Does = fn(&mut Talk) -> &mut Talk;
    let cases: [(Does, &str); 9] = [
        (|t| t.tool("CronCreate", json!({})), "CronCreate"),
        (
            |t| t.tool("mcp__browser__open", json!({})),
            "mcp__browser__open",
        ),
        (|t| t.tool("SomethingNew", json!({})), "SomethingNew"),
        (
            |t| t.tool("Agent", json!({"name": "tester"})),
            "a helper with a name",
        ),
        (|t| t.says("<command-name>/model</command-name>"), "/model"),
        (
            |t| t.says("<bash-input>npm run dev</bash-input>"),
            "a command in the terminal",
        ),
        // It is not known where it is, so not what is in it.
        (|t| t.tool("Skill", json!({"skill": "loop"})), "/loop"),
        (
            |t| t.skill("guard", "---\nname: guard\nhooks:\n  Stop: []\n---\n"),
            "the hooks of a skill",
        ),
        (
            |t| t.row(json!({"type": "system", "content": "<command-name>/goal</command-name>"})),
            "/goal",
        ),
    ];
    for (does, what) in cases {
        let mut talk = Talk::new();
        does(talk.says("Go")).says("Thanks");
        assert_eq!(talk.lost().as_deref(), Some(what));
    }
}

#[test]
fn a_skill_does_not_hide_another_command() {
    let mut talk = Talk::new();
    talk.says("<command-name>/model</command-name>")
        .says("<command-name>/pack:tidy</command-name>")
        .skill("tidy", "Do it.");
    assert_eq!(talk.lost().as_deref(), Some("/model"));
}

#[test]
fn another_mode_counts_and_what_an_earlier_process_did_does_not() {
    let mode =
        |mode: &str| json!({"type": "user", "permissionMode": mode, "message": {"content": "x"}});
    let mut talk = Talk::new();
    talk.at_ms -= 100_000;
    talk.tool("CronCreate", json!({})).row(mode("plan"));
    talk.at_ms = BEGAN_MS;
    talk.row(mode("bypassPermissions"))
        .row(mode("bypassPermissions"));
    assert_eq!(talk.lost(), None);
    talk.row(mode("acceptEdits"));
    assert_eq!(talk.lost().as_deref(), Some("another permission mode"));
}

#[test]
fn helpers_count_too_and_sessions_that_wrote_are_known() {
    let mut talk = Talk::new();
    let peer = |more: Value| {
        let mut origin = json!({"kind": "peer", "from": "s1"});
        origin
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        json!({"type": "user", "origin": origin, "message": {"content": "Hello"}})
    };
    talk.row(peer(json!({"name": "lead"})))
        .row(peer(json!({"name": "own helper", "handback": true})));
    let kept = talk.kept();
    assert_eq!((kept.lost, kept.senders.len()), (None, 1));
    assert!(kept.senders.contains("lead"));
    let block = json!({"type": "tool_use", "id": "t", "name": "Monitor", "input": {}});
    let row = json!({"type": "assistant", "isSidechain": true, "timestamp": "2024-02-01T00:00:00Z",
                     "message": {"content": [block]}});
    talk.write("one/subagents/agent-a.jsonl", &row);
    assert_eq!(talk.lost().as_deref(), Some("Monitor"));
}
