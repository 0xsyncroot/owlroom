//! What a session would lose if its process ended now and began again with
//! `--resume`: read from its conversation. Tried out with the real Claude
//! Code. Whatever is not known to come back counts as lost.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::Path;

use serde_json::Value;

use super::super::overview::TaskStatus;
use super::super::{ClaudeHost, NOT_FOUND};
use super::background::Background;
use super::lines::Line;
use super::place::{Shown, Transcript};
use super::row::millis;
use super::state::Chats;
use super::tail::{Tail, open_line};
use super::text::inside;

/// These leave nothing in the process once they are done. Nothing that waits
/// for a time or an event.
const TOOLS: [&str; 25] = [
    "Agent",
    "AskUserQuestion",
    "Bash",
    "Edit",
    "EnterPlanMode",
    "ExitPlanMode",
    "Glob",
    "Grep",
    "KillShell",
    "LS",
    "ListAgents",
    "MultiEdit",
    "NotebookEdit",
    "PowerShell",
    "Read",
    "SendMessage",
    "Skill",
    "SubagentHandback",
    "Task",
    "TaskOutput",
    "TaskStop",
    "ToolSearch",
    "WebFetch",
    "WebSearch",
    "Write",
];
/// MCP servers that only look something up, or whose service keeps all. Others
/// may remember something, such as an open page.
const SERVERS: [&str; 12] = [
    "atlassian",
    "codegraph",
    "context7",
    "figma",
    "github",
    "gitlab",
    "jira",
    "linear",
    "notion",
    "owlroom-lead",
    "sentry",
    "slack",
];
/// Those of Claude Code that only show something, or whose choice it keeps.
const COMMANDS: [&str; 12] = [
    "autocompact",
    "compact",
    "context",
    "copy",
    "cost",
    "doctor",
    "effort",
    "export",
    "help",
    "rename",
    "status",
    "usage",
];
/// Claude Code tells where a skill is right after the command.
const SKILL_FOLDER: &str = "Base directory for this skill:";

/// What the running process of a session did so far.
#[derive(Debug, Default)]
pub(in super::super) struct Kept {
    since_ms: i64,
    /// The first thing that would be lost.
    pub lost: Option<String>,
    /// From when to when it ran commands. What they started may still run.
    pub commands: Vec<(i64, i64)>,
    /// The other sessions that wrote to it.
    pub senders: HashSet<String>,
    /// Where Claude works now, once it said so.
    pub folder: Option<String>,
    mode: Option<String>,
    began: bool,
    /// The commands that run, by call.
    calls: HashMap<String, i64>,
    /// Skills, and commands that may be one, before Claude Code told where
    /// they are.
    skills: Vec<String>,
}

impl Chats {
    /// `None` when there is no conversation yet. Reads all of it, so ask
    /// rarely. May block.
    pub(in super::super) fn kept(
        &self,
        host: &dyn ClaudeHost,
        id: &str,
    ) -> Result<Option<Kept>, String> {
        let chat = self.of(id);
        let Some(of) = chat.shown(host)? else {
            return Ok(None);
        };
        let since_ms = chat.runs_since_ms().ok_or(NOT_FOUND)?;
        read(of, since_ms).map(Some).map_err(|e| e.to_string())
    }
}

fn read(of: Shown, since_ms: i64) -> std::io::Result<Kept> {
    let mut kept = Kept {
        since_ms,
        ..Kept::default()
    };
    let mut background = Background::new(of.clone(), None);
    background.look(since_ms, None)?;
    let tasks = background.overview().tasks;
    if let Some(task) = tasks.iter().find(|t| t.status == TaskStatus::Running) {
        kept.loses(&format!("a background task: {}", task.title));
    }
    for helper in helpers_of(&of.path, since_ms)? {
        kept.reads(Shown {
            path: of.path.beside(&helper),
            until: None,
        })?;
    }
    // Last, since only here the folder and the mode count.
    (kept.mode, kept.folder, kept.began) = (None, None, false);
    kept.reads(of)?;
    if let Some(skill) = kept.skills.pop() {
        kept.loses(&format!("/{skill}"));
    }
    Ok(kept)
}

/// The conversations of the helpers that worked in this run.
fn helpers_of(path: &Transcript, since_ms: i64) -> std::io::Result<Vec<std::path::PathBuf>> {
    let folder = path.path().with_extension("").join("subagents");
    let files = match std::fs::read_dir(folder) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found = Vec::new();
    for file in files {
        let file = file?;
        let written = file.metadata()?.modified()?;
        let written = written.duration_since(std::time::UNIX_EPOCH);
        let is_new = written.is_ok_and(|at| at.as_millis() as i64 >= since_ms);
        let path = file.path();
        if is_new && path.extension().is_some_and(|kind| kind == "jsonl") {
            found.push(path);
        }
    }
    Ok(found)
}

impl Kept {
    fn loses(&mut self, what: &str) {
        self.lost.get_or_insert_with(|| what.to_string());
    }

    fn reads(&mut self, of: Shown) -> std::io::Result<()> {
        match Tail::new(of).read(|file, line| self.line(file, line)) {
            Ok(true) => Ok(()),
            Ok(false) => Err(std::io::ErrorKind::NotFound.into()),
            Err(e) => Err(e),
        }
    }

    fn line(&mut self, file: &File, line: &Line) {
        if matches!(line, Line::Huge(..)) {
            return self.loses("a line that is too long to read");
        }
        if let Some((value, _)) = open_line(file, line) {
            self.value(&value);
        }
    }

    fn value(&mut self, value: &Value) {
        let at_ms = value["timestamp"].as_str().map(millis);
        if let Some(at_ms) = at_ms {
            self.began = at_ms >= self.since_ms;
        }
        if !self.began {
            return;
        }
        let at_ms = at_ms.unwrap_or(self.since_ms);
        if let Some(folder) = value["cwd"].as_str() {
            self.folder = Some(folder.to_string());
        }
        if let Some(mode) = value["permissionMode"].as_str() {
            match &self.mode {
                Some(first) if first != mode => self.loses("another permission mode"),
                Some(_) => {}
                None => self.mode = Some(mode.to_string()),
            }
        }
        let origin = &value["origin"];
        let is_helper = !(origin["handback"].is_null() && origin["senderTaskId"].is_null());
        if origin["kind"] == "peer" && !is_helper {
            let from = origin["name"].as_str().or_else(|| origin["from"].as_str());
            self.senders.insert(from.unwrap_or_default().to_string());
        }
        match value["type"].as_str() {
            Some("assistant") => self.assistant(value, at_ms),
            Some("user") => self.user(value, at_ms),
            Some("system") => {
                let said = value["content"].as_str().unwrap_or_default();
                if let Some(name) = command_in(said)
                    && !COMMANDS.contains(&name)
                {
                    self.loses(&format!("/{name}"));
                }
            }
            Some("worktree-state") => self.loses("a worktree"),
            _ => {}
        }
    }

    fn assistant(&mut self, value: &Value, at_ms: i64) {
        for block in value["message"]["content"].as_array().into_iter().flatten() {
            let (Some(name), Some(call)) = (block["name"].as_str(), block["id"].as_str()) else {
                continue;
            };
            let input = |key: &str| block["input"][key].as_str().unwrap_or_default();
            match name {
                "Bash" | "PowerShell" => {
                    self.calls.insert(call.to_string(), at_ms);
                }
                "Skill" => {
                    let skill = [input("skill"), input("command")].concat();
                    self.skills.push(skill);
                }
                // One of a team can be written to as long as it is there.
                "Agent" | "Task"
                    if !(input("name").is_empty() && input("team_name").is_empty()) =>
                {
                    self.loses("a helper with a name");
                }
                _ if TOOLS.contains(&name) || is_of_a_known_server(name) => {}
                _ => self.loses(name),
            }
        }
    }

    fn user(&mut self, value: &Value, at_ms: i64) {
        let content = &value["message"]["content"];
        for block in content.as_array().into_iter().flatten() {
            let call = block["tool_use_id"].as_str().unwrap_or_default();
            if let Some(began) = self.calls.remove(call) {
                self.commands.push((began, at_ms));
            }
        }
        let first = || content.as_array()?.first()?["text"].as_str();
        let text = content.as_str().or_else(first).unwrap_or_default();
        if let Some(folder) = text.trim_start().strip_prefix(SKILL_FOLDER) {
            let folder = folder.lines().next().unwrap_or_default().trim();
            let folder = Path::new(folder);
            let is_it = |name: &String| {
                let name = name.rsplit(':').next();
                folder.file_name().and_then(|at| at.to_str()) == name
            };
            if let Some(at) = self.skills.iter().position(is_it) {
                self.skills.remove(at);
            }
            if has_hooks(folder) {
                self.loses("the hooks of a skill");
            }
        } else if value["isMeta"] != true && text.contains("<bash-input>") {
            self.loses("a command in the terminal");
        } else if let Some(name) = command_in(text)
            && !COMMANDS.contains(&name)
        {
            self.skills.push(name.to_string());
        }
    }
}

/// `mcp__codegraph__explore`, or `mcp__plugin_tools_codegraph__explore`.
fn is_of_a_known_server(tool: &str) -> bool {
    let server = tool
        .strip_prefix("mcp__")
        .and_then(|name| name.split_once("__"));
    server.is_some_and(|(server, _)| {
        let name = match server.strip_prefix("plugin_") {
            Some(server) => server.rsplit('_').next().unwrap_or(server),
            None => server,
        };
        SERVERS.contains(&name)
    })
}

/// The command that a person ran, without its slash.
fn command_in(text: &str) -> Option<&str> {
    let begins = ["<command-name>", "<command-message>"];
    let text = text.trim_start();
    begins
        .iter()
        .any(|tag| text.starts_with(tag))
        .then_some(())?;
    Some(inside(text, "command-name")?.trim().trim_start_matches('/'))
}

/// Whether a skill sets hooks, which hold for as long as the process runs.
/// Also when nobody can tell.
fn has_hooks(folder: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(folder.join("SKILL.md")) else {
        return true;
    };
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return false;
    }
    let mut head = lines.take_while(|line| line.trim_end() != "---");
    head.any(|line| {
        line.trim_start()
            .trim_start_matches(['"', '\''])
            .starts_with("hooks")
    })
}

#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;
