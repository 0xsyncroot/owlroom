//! What Claude has running in the background, and the files it changed: read
//! from the transcript, once, and then only what is new.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::super::hook::clean_detail;
use super::super::overview::{ChangedFile, Overview, Task, TaskKind, TaskStatus};
use super::super::{ClaudeHost, NOT_FOUND};
use super::Body;
use super::branch::{At, Branches};
use super::lines::Line;
use super::place::{Shown, is_inside};
use super::row::{Item, Row, millis};
use super::state::Chats;
use super::tail::{Tail, open_line};
use super::teammates;
use super::text::inside;
use crate::db::Database;
use crate::model::Workspace;

const MAX_FINISHED: usize = 20;
const MAX_FILES: usize = 50;

pub(in super::super) struct Background {
    tail: Tail,
    folder: Folder,
    seen: Seen,
}

/// Where the session works.
#[derive(Debug, Clone, Default)]
struct Folder {
    /// As the app names it.
    path: PathBuf,
    /// Without the links in it, as Claude names it.
    real: PathBuf,
}

impl Folder {
    fn new(path: &Path) -> Self {
        let real = path.canonicalize().ok();
        let real = real.map(|real| PathBuf::from(crate::path::plain(&real)));
        Self {
            path: path.to_path_buf(),
            real: real.unwrap_or_else(|| path.to_path_buf()),
        }
    }

    /// The path of a file in this folder, as the app names it.
    fn file(&self, path: &str) -> Option<String> {
        let path = Path::new(path);
        let is_dots = |part| matches!(part, Component::ParentDir | Component::CurDir);
        if self.path.as_os_str().is_empty() || path.components().any(is_dots) {
            return None;
        }
        if path.is_relative() {
            return Some(self.path.join(path).to_string_lossy().into_owned());
        }
        let rest = |folder: &Path| {
            let found = is_inside(path, folder).then(|| path.components())?;
            let rest: PathBuf = found.skip(folder.components().count()).collect();
            (!rest.as_os_str().is_empty()).then_some(rest)
        };
        let rest = rest(&self.path).or_else(|| rest(&self.real))?;
        Some(self.path.join(rest).to_string_lossy().into_owned())
    }
}

#[derive(Default)]
struct Seen {
    branches: Branches,
    /// The calls without a result.
    calls: HashMap<String, Call>,
    /// In the order of the file. `None`: true for every branch.
    events: Vec<(Option<At>, Event)>,
    /// Ends that were told already: Claude writes each more than once.
    ended: HashSet<(String, Option<String>)>,
    /// When Claude wrote the last line, also before the process began that
    /// runs now.
    last_ms: i64,
    before_ms: i64,
    since_ms: i64,
    /// What Claude said last about what runs.
    told: Option<Told>,
    changed: bool,
}

/// All that Claude had running at the end of a turn. Its transcript does not
/// tell every end: this is what its terminal shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Told {
    pub at_ms: i64,
    pub ids: Vec<String>,
}

impl Told {
    /// Whether these are ids of the same kind as in the transcript, and the
    /// list says something about `tasks`.
    fn is_about(&self, tasks: &[Known]) -> bool {
        let known = |id: &String| tasks.iter().any(|known| known.task.id == *id);
        self.ids.is_empty() || self.ids.iter().any(known)
    }

    /// Whether `known` was over by then.
    fn ended(&self, known: &Known) -> bool {
        // A helper with a name rests between two turns, and is told of apart.
        known.name.is_none()
            && known.task.started_ms < self.at_ms
            && !self.ids.contains(&known.task.id)
    }
}

struct Call {
    name: String,
    title: String,
    entry_id: String,
    file: Option<String>,
    /// What `TaskStop` is to stop.
    stops: Option<String>,
}

enum Event {
    Started {
        id: String,
        /// What Claude calls a helper with a name.
        name: Option<String>,
        kind: TaskKind,
        title: String,
        entry_id: String,
        call: String,
        at_ms: i64,
    },
    /// An agent got another message after it had finished.
    Resumed {
        id: String,
        call: String,
        at_ms: i64,
    },
    /// Claude wrote to a helper with a name, busy or not.
    Messaged {
        name: String,
        at_ms: i64,
    },
    Ended {
        id: String,
        call: Option<String>,
        status: TaskStatus,
        at_ms: i64,
    },
    Changed {
        path: String,
        at_ms: i64,
    },
}

impl Background {
    pub(super) fn new(of: Shown, folder: Option<&Path>) -> Self {
        Self {
            tail: Tail::new(of),
            folder: folder.map(Folder::new).unwrap_or_default(),
            seen: Seen::default(),
        }
    }

    pub(super) fn of(&self) -> &Shown {
        self.tail.of()
    }

    /// Read on. True when something is different now. `Err` when it is
    /// another file, or can't be read: start again.
    pub(super) fn look(
        &mut self,
        since_ms: i64,
        told: Option<Told>,
    ) -> Result<bool, std::io::ErrorKind> {
        let Self { tail, folder, seen } = self;
        seen.runs_since(since_ms);
        seen.changed |= seen.told != told;
        seen.told = told;
        match tail.read(|file, line| seen.add(folder, file, line)) {
            Ok(true) => Ok(std::mem::take(&mut seen.changed)),
            Ok(false) => Err(std::io::ErrorKind::NotFound),
            Err(e) => Err(e.kind()),
        }
    }

    pub(super) fn overview(&self) -> Overview {
        self.seen.overview()
    }
}

impl Chats {
    /// What a session has going on now, `None` when that is the same as the
    /// last time with `known`. Its last process here ended at `ended_ms`. May
    /// block.
    pub(in super::super) fn overview(
        &self,
        host: &dyn ClaudeHost,
        id: &str,
        ended_ms: i64,
        known: &mut Option<Background>,
    ) -> Result<Option<Overview>, String> {
        let chat = self.of(id);
        let Some(of) = chat.shown(host)? else {
            *known = None;
            return Ok(Some(Overview::default()));
        };
        let mut failed = None;
        for _ in 0..2 {
            // Asked first: what it wrote before it ended is there now.
            let since_ms = chat.alive_since_ms(Some(&of.path)).max(ended_ms);
            let told = chat.told_running();
            let same = known.take().filter(|known| *known.of() == of);
            let is_new = same.is_none();
            let look = match same {
                Some(same) => same,
                None => Background::new(of.clone(), folder_of(host, id)?.as_deref()),
            };
            let look = known.insert(look);
            match look.look(since_ms, told) {
                Ok(changed) => return Ok((changed || is_new).then(|| look.overview())),
                Err(e) => failed = Some(e),
            }
            *known = None;
        }
        let failed = failed.map(|e| format!("The conversation can't be read: {e}"));
        Err(failed.unwrap_or_default())
    }
}

/// Where a session works.
fn folder_of(host: &dyn ClaudeHost, id: &str) -> Result<Option<PathBuf>, String> {
    let mine = workspace_of(&host.open_db()?, id)?;
    Ok(mine.and_then(|w| w.worktree_path).map(PathBuf::from))
}

pub(super) fn workspace_of(db: &Database, id: &str) -> Result<Option<Workspace>, String> {
    let session = db.get_chat_session(id).map_err(|e| e.to_string())?;
    let workspace_id = session.ok_or(NOT_FOUND)?.workspace_id;
    let workspaces = db.list_workspaces().map_err(|e| e.to_string())?;
    Ok(workspaces.into_iter().find(|w| w.id == workspace_id))
}

/// The text of a line that Claude Code wrote for Claude.
fn text_of(value: &Value) -> Option<&str> {
    let content = match value["type"].as_str()? {
        "queue-operation" => &value["content"],
        "attachment" => &value["attachment"]["prompt"],
        "user" if value["origin"]["kind"] != "human" => &value["message"]["content"],
        _ => return None,
    };
    let first = || content.as_array()?.first()?["text"].as_str();
    content.as_str().or_else(first)
}

/// A note that tasks ended.
pub(super) struct Note {
    /// After a restart one note is about all that were left.
    tasks: Vec<String>,
    call: Option<String>,
    pub status: TaskStatus,
}

pub(super) fn note_of(text: &str) -> Option<Note> {
    let note = text.trim_start().strip_prefix("<task-notification>")?;
    // What the task itself said comes after these.
    let head = &note[..note.find("<summary>").unwrap_or(note.len())];
    let field = |tag| {
        let text = inside(head, tag)?.trim();
        (!text.is_empty()).then(|| text.to_string())
    };
    let status = match field("status")?.as_str() {
        "completed" => TaskStatus::Completed,
        "failed" => TaskStatus::Failed,
        "running" | "pending" => return None,
        _ => TaskStatus::Stopped,
    };
    let tasks = head.split("</task-id>").filter_map(|part| {
        let (_, id) = part.rsplit_once("<task-id>")?;
        Some(id.trim().to_string()).filter(|id| !id.is_empty())
    });
    Some(Note {
        tasks: tasks.collect(),
        call: field("tool-use-id"),
        status,
    })
}

/// The watch (`Monitor`) that is over. Claude Code says so as if the watched
/// command had written it, and gives no status.
fn watch_over(text: &str) -> Option<Note> {
    const HOW: [&str; 3] = ["expired", "stopped", "timed out"];
    let note = text.trim_start().strip_prefix("<task-notification>")?;
    let (head, said) = note.split_once("<summary>Monitor event:")?;
    let is_end = |line: &str| {
        let how = line.trim_start().strip_prefix("[Monitor ");
        how.is_some_and(|how| HOW.iter().any(|one| how.starts_with(one)))
    };
    inside(said, "event")?.lines().any(is_end).then_some(())?;
    Some(Note {
        tasks: vec![inside(head, "task-id")?.trim().to_string()],
        call: None,
        status: TaskStatus::Stopped,
    })
}

impl Seen {
    /// The process began then. What an earlier one left running is over.
    fn runs_since(&mut self, since_ms: i64) {
        if since_ms != self.since_ms {
            self.since_ms = since_ms;
            if self.last_ms < since_ms {
                self.before_ms = self.last_ms;
            }
            self.changed = true;
        }
    }

    fn add(&mut self, folder: &Folder, file: &File, line: &Line) {
        let Some((value, row)) = open_line(file, line) else {
            return;
        };
        let at_ms = value["timestamp"].as_str().map_or(0, millis);
        self.last_ms = self.last_ms.max(at_ms);
        if at_ms < self.since_ms {
            self.before_ms = self.before_ms.max(at_ms);
        }
        let note = text_of(&value).and_then(|text| note_of(text).or_else(|| watch_over(text)));
        if let Some(Note {
            tasks,
            call,
            status,
        }) = note
        {
            for id in tasks {
                if self.ended.insert((id.clone(), call.clone())) {
                    let ended = Event::Ended {
                        id,
                        call: call.clone(),
                        status,
                        at_ms,
                    };
                    self.tell(None, ended);
                }
            }
        }
        for (id, status, ended_ms) in teammates::ended(&value) {
            let at_ms = if ended_ms > 0 { ended_ms } else { at_ms };
            let ended = Event::Ended {
                id,
                call: None,
                status,
                at_ms,
            };
            self.tell(None, ended);
        }
        if let Some(row) = row {
            self.row(folder, &value, row, at_ms);
        }
    }

    fn tell(&mut self, at: Option<At>, event: Event) {
        self.events.push((at, event));
        self.changed = true;
    }

    fn row(&mut self, folder: &Folder, value: &Value, row: Row, at_ms: i64) {
        let (at, rewound) = self.branches.add(&row);
        self.changed |= rewound;
        if row.ends_tools {
            self.calls.clear();
        }
        let blocks = value["message"]["content"].as_array();
        for item in row.items {
            match item {
                Item::Tool { call, entry } => {
                    let Body::Tool { name, title, .. } = entry.body else {
                        continue;
                    };
                    let block = blocks.and_then(|all| all.iter().find(|b| b["id"] == *call));
                    let input = |key: &str| block?["input"][key].as_str();
                    let file = match name.as_str() {
                        "Write" | "Edit" | "MultiEdit" => input("file_path"),
                        "NotebookEdit" => input("notebook_path"),
                        _ => None,
                    };
                    let known = Call {
                        title: input("description").and_then(clean_detail).unwrap_or(title),
                        name,
                        entry_id: entry.id,
                        file: file.and_then(|path| folder.file(path)),
                        stops: input("task_id").map(str::to_string),
                    };
                    self.calls.insert(call, known);
                }
                Item::Result(result) => {
                    let call = self.calls.remove(&result.call);
                    if let Some(call) = call.filter(|_| !result.failed) {
                        let said = &value["toolUseResult"];
                        if let Some(event) = event_of(call, result.call, said, at_ms) {
                            self.tell(Some(at), event);
                        }
                    }
                }
                Item::Entry(_) => {}
            }
        }
    }

    fn overview(&self) -> Overview {
        let is_current = self.branches.current();
        let (mut tasks, mut files) = (Tasks::default(), Vec::new());
        for (at, event) in &self.events {
            if at.is_some_and(|at| !is_current(at)) {
                continue;
            }
            match event {
                Event::Changed { path, at_ms } => files.push((path, *at_ms)),
                _ => tasks.apply(event),
            }
        }
        let mut overview = Overview::default();
        let (mut over, mut running) = (Vec::new(), Vec::new());
        let told = self.told.as_ref().filter(|told| told.is_about(&tasks.0));
        for known in tasks.0 {
            // A note that comes later still says how it ended.
            let gone = told.filter(|told| told.ended(&known));
            let mut task = known.task;
            if task.status == TaskStatus::Running {
                let ended_ms = match gone {
                    _ if task.started_ms < self.since_ms => Some(self.before_ms),
                    gone => gone.map(|told| told.at_ms),
                };
                if let Some(ended_ms) = ended_ms {
                    task.status = TaskStatus::Stopped;
                    task.ended_ms = Some(ended_ms.max(task.started_ms));
                }
            }
            overview.failed += u32::from(task.status == TaskStatus::Failed);
            match task.ended_ms {
                Some(_) => over.push(task),
                None => running.push(task),
            }
        }
        overview.finished = over.len() as u32;
        over.sort_by_key(|task| task.ended_ms);
        over.drain(..over.len().saturating_sub(MAX_FINISHED));
        over.append(&mut running);
        overview.tasks = over;

        let mut known = HashSet::new();
        let newest = files
            .into_iter()
            .rev()
            .filter(|(path, _)| known.insert(*path));
        let newest = newest.take(MAX_FILES).map(|(path, at_ms)| ChangedFile {
            path: path.clone(),
            at_ms,
        });
        overview.files = newest.collect();
        overview
    }
}

/// What the result of `call` says about the background.
fn event_of(call: Call, call_id: String, said: &Value, at_ms: i64) -> Option<Event> {
    let id = |key: &str| {
        let id = said[key].as_str().filter(|id| !id.is_empty());
        id.map(str::to_string)
    };
    if let Some(path) = call.file {
        return Some(Event::Changed { path, at_ms });
    }
    if matches!(call.name.as_str(), "TaskStop" | "KillShell" | "KillBash") {
        let helper = teammates::stopped(said, call.stops.as_deref());
        return Some(Event::Ended {
            id: helper
                .or_else(|| id("task_id"))
                .or_else(|| id("shell_id"))?,
            call: None,
            status: TaskStatus::Stopped,
            at_ms,
        });
    }
    if let Some(id) = id("resumedAgentId") {
        return Some(Event::Resumed {
            id,
            call: call_id,
            at_ms,
        });
    }
    if let Some(name) = teammates::messaged(said) {
        return Some(Event::Messaged { name, at_ms });
    }
    let command = id("backgroundTaskId").or_else(|| match call.name.as_str() {
        "Monitor" => id("taskId"),
        _ => None,
    });
    let agent = || id("agentId").filter(|_| said["isAsync"] == true);
    let (kind, id, name) = match (command, teammates::started(said)) {
        (Some(id), _) => (TaskKind::Command, id, None),
        (None, Some(helper)) => (TaskKind::Agent, helper.id, Some(helper.name)),
        (None, None) => (TaskKind::Agent, agent()?, None),
    };
    let title = match &name {
        Some(name) => format!("{name}: {}", call.title),
        None => call.title,
    };
    Some(Event::Started {
        id,
        name,
        kind,
        title,
        entry_id: call.entry_id,
        call: call_id,
        at_ms,
    })
}

/// In the order they began.
#[derive(Default)]
struct Tasks(Vec<Known>);

struct Known {
    task: Task,
    name: Option<String>,
    /// It got a message while it was busy, and reads it after its turn.
    next_ms: Option<i64>,
    /// The calls that started it, the last one now.
    calls: Vec<String>,
}

impl Known {
    fn start(&mut self, call: &str, at_ms: i64) {
        self.calls.push(call.to_string());
        self.task.started_ms = at_ms;
        self.task.ended_ms = None;
        self.task.status = TaskStatus::Running;
        self.next_ms = None;
    }

    fn is(&self, id: &str) -> bool {
        self.task.id == id || self.name.as_deref() == Some(id)
    }
}

impl Tasks {
    fn find(&mut self, id: &str) -> Option<&mut Known> {
        self.0.iter_mut().rfind(|known| known.is(id))
    }

    fn apply(&mut self, event: &Event) {
        match event {
            Event::Started {
                id,
                name,
                kind,
                title,
                entry_id,
                call,
                at_ms,
            } => {
                if let Some(known) = self.find(id) {
                    known.start(call, *at_ms);
                    return;
                }
                self.0.push(Known {
                    task: Task {
                        id: id.clone(),
                        kind: *kind,
                        title: title.clone(),
                        started_ms: *at_ms,
                        ended_ms: None,
                        status: TaskStatus::Running,
                        entry_id: Some(entry_id.clone()),
                    },
                    name: name.clone(),
                    next_ms: None,
                    calls: vec![call.clone()],
                });
            }
            Event::Resumed { id, call, at_ms } => {
                if let Some(known) = self.find(id) {
                    known.start(call, *at_ms);
                }
            }
            Event::Messaged { name, at_ms } => match self.find(name) {
                Some(known) if known.task.ended_ms.is_none() => known.next_ms = Some(*at_ms),
                Some(known) => {
                    known.task.started_ms = *at_ms;
                    known.task.ended_ms = None;
                    known.task.status = TaskStatus::Running;
                }
                None => {}
            },
            Event::Ended {
                id,
                call,
                status,
                at_ms,
            } => {
                let Some(known) = self.find(id) else { return };
                // Claude hears of the end of a turn late, and wrote meanwhile.
                if known.name.is_some() && *at_ms < known.task.started_ms {
                    return;
                }
                if *status != TaskStatus::Stopped
                    && let Some(next_ms) = known.next_ms.take()
                {
                    known.task.started_ms = next_ms.max(*at_ms);
                    return;
                }
                // A note about an earlier run may come after the next began.
                let is_late = call.as_ref().is_some_and(|call| {
                    known.calls.last() != Some(call) && known.calls.contains(call)
                });
                if known.task.ended_ms.is_none() && !is_late {
                    known.task.ended_ms = Some((*at_ms).max(known.task.started_ms));
                    known.task.status = *status;
                }
            }
            Event::Changed { .. } => {}
        }
    }
}

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;
