//! Leads: the one tool that sessions of a person have, and the sessions they
//! open with it.
//!
//! Claude Code does the rest: it decides what to open, and the sessions write
//! to each other in its own way.

use std::ffi::OsString;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::chat::{LEAD_PATH, Pass, Receiver, Reply, port};
use super::lead_tool::{self, SERVER, Step};
use super::manager::{ClaudeSessions, lock};
use super::own_name::own_name;
use super::team_names::unique_name;
use super::{LiveSession, NOT_FOUND, Viewer};
use crate::model::ChatSession;

/// Holds the session's token in its environment, and is nowhere else.
const ENV_TOKEN: &str = "OWLROOM_LEAD_TOKEN";
const LEAD: &str = "Lead";
pub(super) const CREATED_EVENT: &str = "chat-session-created";
/// A new session may take long to start, with servers of its own.
const TOOL_WAIT_MS: u64 = 10 * 60 * 1000;

/// For `--mcp-config`, next to the person's own servers. `None` when nothing
/// would answer.
pub(super) fn mcp_config() -> Option<String> {
    let port = port()?;
    let server = json!({
        "type": "http",
        "url": format!("http://127.0.0.1:{port}{LEAD_PATH}"),
        "headers": { "Authorization": format!("Bearer ${{{ENV_TOKEN}}}") },
        "alwaysLoad": true,
        "timeout": TOOL_WAIT_MS,
    });
    Some(json!({ "mcpServers": { SERVER: server } }).to_string())
}

/// How long the first prompt waits for Claude to ask for the tool.
const LISTED_WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 5 });
/// Claude has the answer, then.
const LISTED_FOR: Duration = Duration::from_millis(150);

/// Whether Claude knows its tool already. Claude Code connects in the
/// background, and what it is asked before that it does without the tool.
#[derive(Default)]
pub(super) struct ToolSeen(Mutex<(Option<Instant>, Option<Instant>)>);

impl ToolSeen {
    fn listed(&self) {
        lock(&self.0).1.get_or_insert_with(Instant::now);
    }

    /// Ask only once Claude takes prompts.
    pub(super) fn is_ready(&self) -> bool {
        let (asked, listed) = &mut *lock(&self.0);
        let asked = asked.get_or_insert_with(Instant::now);
        asked.elapsed() >= LISTED_WAIT || listed.is_some_and(|at| at.elapsed() >= LISTED_FOR)
    }
}

/// What a process with the tool needs.
pub(super) struct Equipment {
    pub pass: Pass,
    pub env: (&'static str, OsString),
    pub seen: Arc<ToolSeen>,
}

/// One running session that has the tool.
struct Lead {
    seen: Arc<ToolSeen>,
    sessions: Weak<ClaudeSessions>,
    id: String,
    pty_id: u64,
}

/// Lets a process that starts with [`mcp_config`] use the tool until the pass
/// is dropped.
pub(super) fn pass_for(
    sessions: Weak<ClaudeSessions>,
    id: &str,
    pty_id: u64,
    args: &[OsString],
) -> Option<Equipment> {
    let has_tool = |arg: &OsString| arg.to_string_lossy().contains(ENV_TOKEN);
    args.iter().any(has_tool).then(|| {
        let seen = Arc::<ToolSeen>::default();
        let lead = Lead {
            seen: seen.clone(),
            sessions,
            id: id.to_string(),
            pty_id,
        };
        let pass = Pass::new(LEAD_PATH, Arc::new(lead));
        let token = pass.token.clone().into();
        Equipment {
            pass,
            env: (ENV_TOKEN, token),
            seen,
        }
    })
}

#[cfg(test)]
pub(super) fn tool_of(sessions: &Arc<ClaudeSessions>, id: &str, pty_id: u64) -> impl Receiver {
    Lead {
        seen: sessions.chats.tool_of(id).unwrap_or_default(),
        sessions: Arc::downgrade(sessions),
        id: id.to_string(),
        pty_id,
    }
}

impl Receiver for Lead {
    fn receive(&self, message: Value) -> Reply {
        if message["method"] == "tools/list" {
            self.seen.listed();
        }
        let sessions = self.sessions.upgrade();
        let live = sessions.as_ref().and_then(|all| all.get(&self.id));
        let live = live.filter(|live| live.pty_id == self.pty_id);
        let name = || {
            let (sessions, live) = (sessions.as_ref()?, live.as_ref()?);
            sessions.address_of(live)
        };
        let (id, name, task) = match lead_tool::step(&message, name) {
            Step::Reply(reply) => return Reply::With(reply),
            Step::Nothing => return Reply::Noted,
            Step::Open { id, name, task } => (id, name, task),
        };
        let (Some(sessions), Some(live)) = (sessions, live) else {
            let why = "This session has ended";
            return Reply::With(lead_tool::opened(id, Err(why)));
        };
        let Some(runtime) = sessions.runtime() else {
            return Reply::With(lead_tool::opened(id, Err("Try again")));
        };
        let (done, answer) = oneshot::channel();
        runtime.spawn(async move {
            let lead = live.chat_session_id;
            let opened = sessions.open_child(&lead, live.pty_id, &name, &task).await;
            let opened = opened.as_deref().map_err(String::as_str);
            let _ = done.send(lead_tool::opened(id, opened));
        });
        // The session is there, whether or not Claude still listens.
        let gone = Box::new(|| {});
        Reply::Later { answer, gone }
    }
}

impl ClaudeSessions {
    /// Add a lead to a workspace. It starts when somebody opens it.
    pub async fn create_lead(self: &Arc<Self>, workspace_id: &str) -> Result<ChatSession, String> {
        self.create_named(workspace_id.to_string(), LEAD, None)
            .await
    }

    /// Names are addresses, so no two are the same, and none is a person's.
    async fn create_named(
        self: &Arc<Self>,
        workspace_id: String,
        name: &str,
        parent: Option<&str>,
    ) -> Result<ChatSession, String> {
        let host = self.host().ok_or("Claude sessions are not ready yet")?;
        let (sessions, name) = (self.clone(), name.to_string());
        let parent = parent.map(str::to_string);
        let create = move || {
            let failed = |_| "The session could not be created".to_string();
            let _one_at_a_time = sessions.naming();
            let db = host.open_db()?;
            let mut taken = db.claude_names().map_err(failed)?;
            taken.extend(sessions.team.people().into_iter().map(|one| one.name));
            let name = unique_name(&name, taken.iter().map(String::as_str));
            let session = db.create_named_session(&workspace_id, &name, parent.as_deref());
            let session = session.map_err(failed)?;
            sessions.learn_home(&*host, &session.id);
            Ok(session)
        };
        let created = tokio::task::spawn_blocking(create).await;
        created.map_err(|e| format!("The session could not be created: {e}"))?
    }

    /// What other sessions call `live`. One that got no name from us has the
    /// one that Claude gave it for this run. May block.
    pub(super) fn address_of(&self, live: &LiveSession) -> Option<String> {
        let given = live.claude_name.clone();
        if given.is_some() && (live.is_lead || live.parent_session_id.is_some()) {
            return given;
        }
        let id = &live.chat_session_id;
        let own = self
            .chats
            .claude_of(id)
            .and_then(|(config_dir, claude_id)| {
                let pid = self.running(id).and_then(|running| running.pty.pid);
                own_name(&config_dir, pid, claude_id.as_deref())
            });
        own.or(given)
    }

    /// The same, and it stays so: the sessions it opens write to that name, also
    /// after a restart.
    async fn known_as(self: &Arc<Self>, live: &LiveSession) -> Option<String> {
        let (sessions, live) = (self.clone(), live.clone());
        let keep = move || {
            let name = sessions.address_of(&live)?;
            if live.claude_name.as_ref() != Some(&name) {
                let host = sessions.host()?;
                let id = &live.chat_session_id;
                let saved = host.open_db().ok()?.set_claude_name(id, &name);
                saved.ok()?;
                sessions.learn_home(&*host, id);
                sessions.touched(id);
            }
            Some(name)
        };
        tokio::task::spawn_blocking(keep).await.ok().flatten()
    }

    /// The process `pty_id` of `lead` opens a session that begins with `task`.
    /// Returns its name. Nothing is left of one that doesn't start, or whose
    /// lead was stopped meanwhile.
    async fn open_child(
        self: &Arc<Self>,
        lead: &str,
        pty_id: u64,
        name: &str,
        task: &str,
    ) -> Result<String, String> {
        let live = self.get(lead).ok_or(NOT_FOUND)?;
        let asks = self.known_as(&live).await;
        let asks = Viewer::session(asks.as_deref().unwrap_or(LEAD));
        let child = self.create_named(live.workspace_id, name, Some(lead));
        let child = child.await?;
        let name = child.claude_name.clone().unwrap_or_default();
        if let Some(host) = self.host() {
            host.opened_by(&child.id, lead);
        }
        self.tell_row(&child);
        let leads = || match self.get(lead).is_some_and(|live| live.pty_id == pty_id) {
            true => Ok(()),
            false => Err("The lead was stopped".to_string()),
        };
        let mut begun = leads();
        if begun.is_ok() {
            begun = self.send_with_files(&child.id, task.into(), asks).await;
        }
        // Whoever stopped the lead with its sessions may have come before this
        // one ran.
        if let Err(why) = begun.and_then(|()| leads()) {
            self.drop_child(child).await;
            return Err(why);
        }
        self.did_by_claude(lead, "opened_session", &name);
        Ok(name)
    }

    /// A row that the clients don't have yet, or that is archived now.
    fn tell_row(&self, session: &ChatSession) {
        if let Some(host) = self.host()
            && let Ok(row) = serde_json::to_value(session)
        {
            host.emit(CREATED_EVENT, row);
        }
    }

    async fn drop_child(&self, child: ChatSession) {
        let Some(host) = self.host() else { return };
        let id = child.id.clone();
        // Before it is stopped, so that nobody starts it again in between.
        let archive = move || {
            let db = host.open_db().ok()?;
            db.archive_chat_session_only(&id).ok()?;
            db.get_chat_session(&id).ok().flatten()
        };
        let archived = tokio::task::spawn_blocking(archive).await;
        self.stop(&child.id).await;
        if let Some(archived) = archived.ok().flatten() {
            self.tell_row(&archived);
        }
    }

    /// `by` ends a session, and with it the ones it opened. A person at
    /// another machine only ends those they may see.
    pub async fn stop_with_children(self: &Arc<Self>, id: &str, by: Viewer) {
        // The lead first, so that it opens no more.
        self.stop_by(id, by.clone()).await;
        let Some(host) = self.host() else { return };
        let lead = id.to_string();
        let children = move || host.open_db().ok()?.sessions_opened_by(&lead).ok();
        let children = tokio::task::spawn_blocking(children).await;
        let children = children.ok().flatten().unwrap_or_default();
        let mut stops = tokio::task::JoinSet::new();
        for child in children {
            if self.may_send(&child, &by) {
                let (sessions, by) = (self.clone(), by.clone());
                stops.spawn(async move { sessions.stop_by(&child, by).await });
            }
        }
        while stops.join_next().await.is_some() {}
    }
}
