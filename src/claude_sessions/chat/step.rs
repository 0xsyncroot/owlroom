//! What a session does right now: the tool that runs, from the transcript.

use std::fs::File;
use std::io;

use serde_json::Value;

use super::super::ClaudeHost;
use super::super::hook::clean_detail;
use super::super::step::ClaudeStep;
use super::Body;
use super::lines::Line;
use super::place::Shown;
use super::row::Item;
use super::state::{Chats, State, lock};
use super::tail::{Tail, open_line};

/// A tool that runs began in the last part of the file.
const LAST_BYTES: u64 = 256 * 1024;
/// Claude's list of tasks is short.
const MAX_TASKS: usize = 200;

pub(in super::super) struct Steps {
    tail: Tail,
    seen: Seen,
}

#[derive(Default)]
struct Seen {
    /// The calls without a result, newest last.
    running: Vec<(String, Call)>,
    tasks: Vec<Task>,
}

struct Call {
    step: ClaudeStep,
    input: Value,
}

/// One of Claude's own list.
struct Task {
    id: String,
    subject: String,
    active: bool,
}

impl Steps {
    pub(super) fn new(of: Shown) -> io::Result<Self> {
        Ok(Self {
            tail: Tail::near_end(of, LAST_BYTES)?,
            seen: Seen::default(),
        })
    }

    pub(super) fn of(&self) -> &Shown {
        self.tail.of()
    }

    /// What runs now and began at `since_ms` or later. `Err` when it has to
    /// be looked at from the start.
    pub(super) fn look(&mut self, since_ms: i64) -> Result<Option<ClaudeStep>, ()> {
        let seen = &mut self.seen;
        match self.tail.read(|file, line| seen.add(file, line)) {
            Ok(true) => Ok(self.seen.newest(since_ms)),
            _ => Err(()),
        }
    }
}

impl Chats {
    /// What the process `pty_id` of a session does. `known` is for the next
    /// time. May block.
    pub(in super::super) fn step(
        &self,
        host: &dyn ClaudeHost,
        id: &str,
        pty_id: u64,
        known: &mut Option<Steps>,
    ) -> Option<ClaudeStep> {
        let chat = self.get(id)?;
        let run = |state: &State| {
            let run = state.run.as_ref().filter(|run| run.pty_id == pty_id);
            run.map(|run| run.since_ms)
        };
        let since_ms = run(&lock(&chat.state))?;
        let of = chat.shown(host).ok()??;
        if known.as_ref().is_none_or(|known| *known.of() != of) {
            *known = Steps::new(of).ok();
        }
        let step = known.as_mut()?.look(since_ms);
        step.unwrap_or_else(|()| {
            *known = None;
            None
        })
    }
}

impl Seen {
    fn add(&mut self, file: &File, line: &Line) {
        let Some((value, Some(row))) = open_line(file, line) else {
            return;
        };
        if row.ends_tools {
            self.running.clear();
        }
        let blocks = value["message"]["content"].as_array();
        for item in row.items {
            match item {
                Item::Tool { call, entry } => {
                    let Body::Tool { name, title, .. } = entry.body else {
                        continue;
                    };
                    let block = blocks.and_then(|all| all.iter().find(|b| b["id"] == *call));
                    let input = block.map_or(Value::Null, |block| block["input"].clone());
                    let step = ClaudeStep {
                        about: input["description"].as_str().and_then(clean_detail),
                        title: match title == name {
                            true => title,
                            false => format!("{name}: {title}"),
                        },
                        name,
                        at_ms: entry.at_ms,
                        more: 0,
                    };
                    self.running.push((call, Call { step, input }));
                }
                Item::Result(result) => {
                    let at = self.running.iter().position(|(c, _)| *c == result.call);
                    if let Some((_, call)) = at.map(|at| self.running.remove(at))
                        && !result.failed
                    {
                        self.tasks_changed(&call, &value["toolUseResult"]);
                    }
                }
                Item::Entry(_) => {}
            }
        }
    }

    /// Claude keeps a list of what it does with these tools.
    fn tasks_changed(&mut self, call: &Call, result: &Value) {
        let input = &call.input;
        let subject = |of: &Value| {
            let texts = ["activeForm", "subject", "content"];
            let mut texts = texts.iter().filter_map(|key| of[key].as_str());
            texts.find_map(clean_detail)
        };
        match call.step.name.as_str() {
            "TodoWrite" => {
                let todos = input["todos"].as_array().map(Vec::as_slice);
                let todos = todos.unwrap_or_default().iter().take(MAX_TASKS);
                let task = |todo: &Value| {
                    Some(Task {
                        id: String::new(),
                        subject: subject(todo)?,
                        active: todo["status"] == "in_progress",
                    })
                };
                self.tasks = todos.filter_map(task).collect();
            }
            "TaskCreate" => {
                if let Some(id) = result["task"]["id"].as_str()
                    && let Some(subject) = subject(input)
                    && self.tasks.len() < MAX_TASKS
                {
                    self.tasks.push(Task {
                        id: id.to_string(),
                        subject,
                        active: false,
                    });
                }
            }
            "TaskUpdate" => {
                let named = |task: &&mut Task| input["taskId"] == *task.id;
                if let Some(task) = self.tasks.iter_mut().find(named) {
                    task.subject = subject(input).unwrap_or(std::mem::take(&mut task.subject));
                    if let Some(status) = input["status"].as_str() {
                        task.active = status == "in_progress";
                    }
                }
            }
            _ => {}
        }
    }

    fn newest(&self, since_ms: i64) -> Option<ClaudeStep> {
        let running = self.running.iter().map(|(_, call)| &call.step);
        let running: Vec<_> = running.filter(|step| step.at_ms >= since_ms).collect();
        let mut step = (*running.last()?).clone();
        step.more = running.len() as u32 - 1;
        let task = || self.tasks.iter().rfind(|task| task.active);
        step.about = step.about.or_else(|| Some(task()?.subject.clone()));
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use super::super::transcript_tests::{Talk, answer, result, tool};
    use super::*;
    use serde_json::json;

    fn look(talk: &Talk) -> Option<ClaudeStep> {
        Steps::new(talk.shown()).unwrap().look(0).unwrap()
    }

    #[test]
    fn the_newest_tool_that_runs_is_the_step() {
        let mut talk = Talk::new();
        talk.asks("Go");
        let mut steps = Steps::new(talk.shown()).unwrap();
        assert_eq!(steps.look(0), Ok(None));
        let input = json!({"file_path": "/a/hub.rs", "old_string": "a", "new_string": "b"});
        talk.add(answer("m", tool("t1", "Edit", input)));
        let step = steps.look(0).unwrap().unwrap();
        assert_eq!((step.title.as_str(), step.more), ("Edit: hub.rs", 0));
        assert_eq!(step.about, None);
        let what = format!("Run\n{}", "x".repeat(300));
        let input = json!({"command": "cargo test", "description": what});
        talk.add(answer("m", tool("t2", "Bash", input)));
        let step = steps.look(0).unwrap().unwrap();
        assert_eq!((step.name.as_str(), step.more), ("Bash", 1));
        assert!(step.title.starts_with("Bash: Run") && !step.title.contains('\n'));
        assert!(step.title.chars().count() <= 130);
        let about = step.about.as_deref().unwrap();
        assert!(about.starts_with("Run") && !about.contains('\n'));
        assert!(about.chars().count() <= 120);
        assert_eq!(look(&talk), Some(step), "the same from the start");
        // An earlier process began these.
        assert_eq!(steps.look(i64::MAX), Ok(None));
        talk.add(result("t2", "ok"));
        assert_eq!(steps.look(0).unwrap().unwrap().name, "Edit");
        talk.add(result("t1", "ok"));
        assert_eq!(steps.look(0), Ok(None));
    }

    #[test]
    fn a_tool_of_a_turn_that_is_over_is_no_step() {
        let mut talk = Talk::new();
        talk.asks("Go");
        talk.add(answer("m", tool("t1", "Read", json!({"file_path": "/a"}))));
        assert!(look(&talk).is_some());
        talk.asks("[Request interrupted by user]");
        assert_eq!(look(&talk), None);
    }

    #[test]
    fn the_task_on_claudes_list_says_what_it_is_for() {
        let mut talk = Talk::new();
        talk.asks("Go");
        let input = json!({"subject": "Fix it", "description": "d"});
        talk.add(answer("m", tool("t1", "TaskCreate", input)));
        let mut created = result("t1", "Task #1 created");
        created["toolUseResult"] = json!({"task": {"id": "1", "subject": "Fix it"}});
        talk.add(created);
        talk.add(answer("m", tool("t2", "Bash", json!({"command": "ls"}))));
        assert_eq!(look(&talk).unwrap().about, None);
        let input = json!({"taskId": "1", "status": "in_progress"});
        talk.add(answer("m", tool("t3", "TaskUpdate", input)));
        talk.add(result("t3", "ok"));
        let step = look(&talk).unwrap();
        assert_eq!(
            (step.name.as_str(), step.about.as_deref()),
            ("Bash", Some("Fix it"))
        );
        let todos = json!([{"content": "a", "activeForm": "Doing a", "status": "in_progress"}]);
        talk.add(answer(
            "m",
            tool("t4", "TodoWrite", json!({ "todos": todos })),
        ));
        talk.add(result("t4", "ok"));
        assert_eq!(look(&talk).unwrap().about.as_deref(), Some("Doing a"));
    }

    #[test]
    fn only_the_end_of_a_long_file_is_read() {
        let mut talk = Talk::new();
        talk.asks("Go");
        talk.add(answer("m", tool("old", "Read", json!({"file_path": "/a"}))));
        for _ in 0..3 {
            talk.says(&"x".repeat(LAST_BYTES as usize / 2));
        }
        talk.add(answer("m", tool("t1", "Read", json!({"file_path": "/b"}))));
        let step = look(&talk).unwrap();
        assert_eq!((step.title.as_str(), step.more), ("Read: b", 0));
    }
}
