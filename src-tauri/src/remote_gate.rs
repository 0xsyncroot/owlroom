//! What a paired machine may see and do on this one.
//!
//! A Claude session is private until its host presses "Share session". This
//! module decides, for every method and event that crosses to a paired
//! machine, which chat sessions it is about, and refuses when one of them is
//! private. It denies by default: a method or event without a rule here is
//! not served at all.
//!
//! Sessions of other agents (Codex, Antigravity) stay visible, as before.

use owlroom::db::Database;
use owlroom::scheduling::ScheduledTask;
use serde_json::{Value, json};

use crate::commands::factory::manage::worker_workspaces;

pub(crate) use owlroom::claude_sessions::NOT_FOUND;

/// Every param a handler reads a chat session from. All that are present
/// must be visible: handlers disagree on which spelling wins, so checking
/// one would let the other name a private session.
pub(crate) const SESSION_KEYS: &[&str] = &[
    "chat_session_id",
    "session_id",
    "session",
    "chatSessionId",
    "sessionId",
    "source_chat_session_id",
    "caller_session_id",
    "OWLROOM_SESSION_ID",
];

/// The same for an attachment.
pub(crate) const ATTACHMENT_KEYS: [&str; 2] = ["attachment_id", "attachmentId"];

/// What a "+" of a paired machine is answered. It keeps people from opening one
/// by mistake: commands, routines and factories still may.
pub(crate) const NO_NEW_SESSIONS: &str =
    "Only the person at the host machine can open a new session there";

/// How a method names the chat sessions it is about. [`SESSION_KEYS`] are
/// checked for every rule; the rule says what else there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MethodRule {
    /// About the app, a repository or a workspace. May still name a session.
    Open,
    /// Must name a session.
    Session,
    /// An attachment id.
    Attachment,
    /// A routine or wakeup, by `id` or `name`.
    Routine,
    /// An agent's own credential.
    ChildCredential,
    /// A factory run.
    Run,
    /// A factory proposal.
    Proposal,
    /// About a factory. Ids of private sessions are left out.
    Board,
    /// Lists chat sessions: private ones are left out.
    ListSessions,
    /// Lists routines: those of private sessions are left out.
    ListRoutines,
    /// The start-up snapshot: messages of private sessions are left out.
    InitialData,
    /// Opens a new chat session by hand: only for the person at this machine.
    Opens,
    /// Ends the named session; its replacement counts as shared.
    Replaces,
    /// Archives a workspace, and may delete what was said in it. All its
    /// sessions must be visible.
    ArchivesWorkspace,
    /// Looks at the files of a workspace, or which of them changed. One of its
    /// sessions must be visible.
    LooksIntoWorkspace,
    /// Reads the changes of a file in `worktree_path`, which must be the folder
    /// of a workspace with a visible session: git shows files of any folder it
    /// is given.
    ReadsChanges,
    /// Only for the person at this machine.
    HostOnly,
}

pub(crate) fn method_rule(method: &str) -> Option<MethodRule> {
    use MethodRule::*;
    Some(match method {
        "capabilities"
        | "version"
        | "list_repositories"
        | "list_workspaces"
        | "restore_workspace"
        | "allow_workspace_code"
        | "workspace_code_head"
        | "read_plan_file"
        | "plugin.list"
        | "plugin.invoke"
        | "scm.detect_provider"
        // Without a session these target a workspace.
        | "schedule_wakeup"
        | "routine.create"
        // A person's own shell. The transport lets a connection reach only
        // the shells it opened.
        | "spawn_pty"
        | "write_pty"
        | "resize_pty"
        | "close_pty"
        // Refused for remote callers by the document handlers.
        | "doc.publish"
        | "doc.search"
        | "doc.meta"
        | "doc.decisions"
        // List shared sessions, who is in them and what this person is asked
        // there, only.
        | "list_claude_sessions"
        | "list_claude_tags"
        | "list_team" => Open,

        "load_file_diff" | "load_commit_file_diff" => ReadsChanges,
        "load_initial_data" => InitialData,
        "list_chat_sessions" => ListSessions,
        "create_chat_session" | "create_workspace" | "create_review_workspace" => Opens,
        "archive_chat_session" => Replaces,
        "archive_workspace" => ArchivesWorkspace,
        "load_diff_files"
        | "list_workspace_files"
        | "read_workspace_file"
        | "read_workspace_file_bytes" => LooksIntoWorkspace,

        "get_chat_session"
        | "get_chat_snapshot"
        | "rename_chat_session"
        | "load_chat_history"
        | "load_chat_history_page"
        | "load_completed_turns"
        | "load_attachments_for_session"
        | "prepare_cross_harness_migration"
        | "get_subagent_runs"
        | "resolve_subagent_model"
        | "stop_agent_background_task"
        | "send_chat_message"
        | "steer_queued_chat_message"
        | "list_session_additional_dirs"
        | "add_session_additional_dir"
        | "remove_session_additional_dir"
        | "clear_session_additional_dirs"
        | "stop_agent"
        | "reset_agent_session"
        | "clear_attention"
        | "submit_agent_answer"
        | "submit_agent_approval"
        | "submit_plan_approval"
        | "list_chat_child_processes"
        | "list_child_runs"
        | "request_child_run_stop"
        | "open_claude_session"
        | "leave_claude_session"
        | "write_claude_session"
        | "resize_claude_session"
        | "stop_claude_session"
        | "list_claude_session_prompts"
        | "list_claude_session_activity"
        | "get_claude_session_overview"
        | "get_claude_instructions"
        | "open_claude_chat"
        | "load_claude_chat"
        | "load_claude_chat_file"
        | "leave_claude_chat"
        | "answer_claude_ask"
        | "give_claude_answer"
        | "answer_claude_question"
        | "set_claude_permission_mode"
        | "take_back_claude_message" => Session,

        "load_attachment_data" => Attachment,
        "routine.list" => ListRoutines,
        "routine.update" | "routine.delete" | "routine.run" | "routine.pause"
        | "routine.resume" => Routine,
        "child_run.start" | "child_run.update" | "child_run.finish" | "child_run.poll" => {
            ChildCredential
        }

        "delete_workspaces_bulk"
        | "set_claude_session_shared"
        | "fork_claude_session"
        | "get_session_agents"
        | "switch_session_agent"
        | "get_session_models"
        | "change_session_model"
        | "get_session_servers"
        | "get_session_shell"
        | "get_cowork_identity"
        | "set_cowork_identity"
        | "rename_team_member"
        | "set_workspace_shared"
        | "set_project_shared"
        | "list_shared_workspaces"
        | "list_shared_projects" => HostOnly,

        "factory_run_resume" | "factory_run_stop" | "factory_run_report" | "factory_run_nudge" => {
            Run
        }
        "factory_proposal_get" | "factory_proposal_dismiss" => Proposal,
        "factory_proposal_list" | "factory_proposal_clear_refusal" => Session,
        // The board: tasks, decisions and numbers of a factory.
        "factory_list"
        | "factory_get"
        | "factory_status"
        | "factory_create"
        | "factory_update_settings"
        | "factory_pause"
        | "factory_resume"
        | "factory_complete"
        | "factory_archive"
        | "factory_task_create"
        | "factory_task_update"
        | "factory_task_move"
        | "factory_task_block"
        | "factory_task_restart"
        | "factory_task_link"
        | "factory_backlog_reorder"
        | "factory_run_spawn"
        | "factory_review_spawn"
        | "factory_runs"
        | "factory_roles"
        | "factory_decision_record"
        | "factory_owner_action_add"
        | "factory_owner_action_complete"
        | "factory_lesson_record"
        | "factory_events"
        | "factory_usage"
        | "factory_task_request_changes"
        | "factory_insights"
        | "factory_overview"
        | "factory_describe_review_loop"
        | "factory_review_loop_answer"
        | "factory_review_loop_override"
        | "factory_task_review_rounds"
        | "factory_get_overview"
        | "factory_task_story"
        | "factory_portfolio"
        | "factory_link_pr"
        | "factory_validate_setup"
        | "factory_setup_estimate" => Board,

        _ => return None,
    })
}

/// How a forwarded event names its chat session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventRule {
    /// About a workspace, a factory or a plain shell.
    Open,
    /// A review link, see [`hide_review`].
    ReviewLink,
    /// `chat_session_id` or `session_id`.
    Session,
    /// The payload is the session's row.
    SessionRow,
    /// `tab_id` of an agent task's terminal tab.
    AgentTab,
    /// A `LiveSession`, see [`changed_payload`].
    LiveSession,
}

pub(crate) use crate::claude_host::CLAUDE_SESSION_CHANGED;

pub(crate) fn event_rule(event: &str) -> Option<EventRule> {
    use EventRule::*;
    Some(match event {
        "workspace-renamed"
        | "workspaces-changed"
        | "workspace_env_progress"
        | "pty-output"
        | "pty-exit"
        | "factory-updated" => Open,
        crate::commands::review_workspace::LINK_UPDATED_EVENT => ReviewLink,
        "chat-session-created" => SessionRow,
        "agent-task-output" => AgentTab,
        CLAUDE_SESSION_CHANGED => LiveSession,
        "agent-stream"
        | "subagent-run-updated"
        | "subagent-control-resolved"
        | "subagent-runs-invalidated"
        | "agent-permission-prompt"
        | "agent-background-task"
        | "agent-attachment-created"
        | "agent-conclusion-created"
        | "checkpoint-created"
        | "chat-turn-started"
        | "chat-turn-settings"
        | "chat-system-message"
        | "session-renamed"
        | "workflow-activity-status" => Session,
        owlroom::claude_sessions::activity::ACTIVITY_EVENT => Session,
        owlroom::claude_sessions::overview::OVERVIEW_EVENT => Session,
        owlroom::process_watch::EVENT_NAME => Session,
        crate::commands::chat::child_runs::CHILD_RUN_UPDATED_EVENT => Session,
        _ => return None,
    })
}

/// Answers questions about this machine's sessions for one call or event.
pub(crate) struct Gate<'a> {
    pub db: &'a Database,
    /// `ClaudeSessions::is_shared`.
    pub is_shared: &'a dyn Fn(&str) -> bool,
    /// Whether Claude has a terminal in the session, whatever is stored.
    pub runs_claude: &'a dyn Fn(&str) -> bool,
    /// The session an agent credential belongs to.
    pub session_for_credential: &'a dyn Fn(&str) -> Option<String>,
}

impl Gate<'_> {
    pub(crate) fn is_visible(&self, chat_session_id: &str) -> bool {
        // The same question without a gate: `claude_session::open_to_paired`.
        (self.is_shared)(chat_session_id)
            || (!(self.runs_claude)(chat_session_id)
                && crate::commands::agent_backends::session_runs_other_harness(
                    self.db,
                    chat_session_id,
                ))
    }

    /// Whether every session of the workspace is visible, closed ones too.
    fn is_all_visible(&self, workspace_id: &str) -> bool {
        let sessions = self.db.list_chat_sessions_for_workspace(workspace_id, true);
        sessions.is_ok_and(|all| all.iter().all(|s| self.is_visible(&s.id)))
    }

    /// Whether a session of the workspace that is in use is visible.
    fn is_any_visible(&self, workspace_id: &str) -> bool {
        let sessions = self
            .db
            .list_chat_sessions_for_workspace(workspace_id, false);
        sessions.is_ok_and(|all| all.iter().any(|s| self.is_visible(&s.id)))
    }

    fn require(&self, chat_session_id: Option<&str>) -> Result<(), String> {
        match chat_session_id {
            Some(id) if self.is_visible(id) => Ok(()),
            _ => Err(NOT_FOUND.into()),
        }
    }

    /// Before running `method`. `Err` is the answer for the client.
    pub(crate) fn admit(&self, method: &str, params: &Value) -> Result<MethodRule, String> {
        // The words a client recognises as "this machine is older".
        let rule = method_rule(method).ok_or_else(|| format!("Unknown method: {method}"))?;
        let text = |key: &str| params.get(key).and_then(Value::as_str);

        let mut named = false;
        for id in SESSION_KEYS.iter().filter_map(|key| text(key)) {
            // An empty value names nothing; the handlers reject it themselves.
            if !id.trim().is_empty() {
                named = true;
                self.require(Some(id))?;
            }
        }
        match rule {
            MethodRule::Opens => return Err(NO_NEW_SESSIONS.into()),
            MethodRule::Session | MethodRule::Replaces if !named => {
                return Err("missing chat_session_id".into());
            }
            MethodRule::Attachment => {
                // Both spellings, for the same reason as `SESSION_KEYS`.
                for id in ATTACHMENT_KEYS.iter().filter_map(|key| text(key)) {
                    self.require(self.attachment_session(id).as_deref())?;
                }
            }
            MethodRule::Routine => {
                // `name` beside an `id` is the routine's new name.
                let target = text("id").or_else(|| text("name")).unwrap_or_default();
                for task in self.routines(target)? {
                    self.require_routine(&task)?;
                }
            }
            MethodRule::ChildCredential => {
                let session =
                    text("child_auth").and_then(|auth| (self.session_for_credential)(auth));
                self.require(session.as_deref())?;
            }
            MethodRule::Run => {
                let session = text("run_id").and_then(|id| self.run_session(id));
                self.require(session.as_deref())?;
            }
            MethodRule::Proposal => {
                let session = text("id")
                    .and_then(|id| owlroom::factory::proposal::get(self.db, id).ok())
                    .map(|proposal| proposal.chat_session_id);
                self.require(session.as_deref())?;
            }
            MethodRule::ArchivesWorkspace => {
                let workspace = text("workspace_id").unwrap_or_default();
                if !self.is_all_visible(workspace) {
                    return Err("Only the host can archive this workspace".into());
                }
            }
            MethodRule::LooksIntoWorkspace => {
                if !self.is_any_visible(text("workspace_id").unwrap_or_default()) {
                    return Err(NOT_FOUND.into());
                }
            }
            MethodRule::ReadsChanges => {
                let folder = text("worktree_path").unwrap_or_default();
                let there = self.db.workspaces_in_folder(folder);
                if !there.is_ok_and(|all| all.iter().any(|id| self.is_any_visible(id))) {
                    return Err(NOT_FOUND.into());
                }
            }
            MethodRule::Board
                if method == "factory_archive" && params["archive_workers"] == json!(true) =>
            {
                let factory = text("factory_id").unwrap_or_default();
                let workers = worker_workspaces(self.db, factory);
                if !workers.is_ok_and(|all| all.iter().all(|id| self.is_all_visible(id))) {
                    return Err("Only the host can archive the workspaces of this factory".into());
                }
            }
            MethodRule::HostOnly => {
                return Err("Only the host machine can do this".into());
            }
            _ => {}
        }
        Ok(rule)
    }

    /// Take private sessions out of a result.
    pub(crate) fn filter_result(&self, rule: MethodRule, result: &mut Value) {
        match rule {
            MethodRule::ListSessions => self.keep(Some(result), "id"),
            MethodRule::ListRoutines => {
                if let Value::Array(rows) = result {
                    // As `require_routine`.
                    rows.retain(|row| match &row["chat_session_id"] {
                        Value::String(id) => self.is_visible(id),
                        id => id.is_null() && !row["remote_sender"].is_null(),
                    });
                } else {
                    *result = json!([]);
                }
                self.hide_ids(result);
            }
            MethodRule::Routine | MethodRule::Board => self.hide_ids(result),
            MethodRule::InitialData => {
                self.keep(result.get_mut("last_messages"), "chat_session_id");
                if let Value::Object(data) = result {
                    // They don't say which session they are from.
                    data.remove("last_prompts");
                    // So their app shows no button for it.
                    data.insert("may_open_sessions".into(), json!(false));
                }
                let links = result.get_mut("workspace_scm_links");
                for link in links.and_then(Value::as_array_mut).into_iter().flatten() {
                    hide_review(link, |id| self.is_visible(id));
                }
            }
            _ => {}
        }
        match result {
            Value::Array(rows) => rows.iter_mut().for_each(|row| self.hide_parent(row)),
            row => self.hide_parent(row),
        }
    }

    /// Of a session's row: the lead that opened it, when that is private.
    pub(crate) fn hide_parent(&self, row: &mut Value) {
        if let Some(parent) = row.get_mut("parent_session_id")
            && parent.as_str().is_some_and(|id| !self.is_visible(id))
        {
            *parent = Value::Null;
        }
    }

    /// Replace the ids of private sessions in `value` by null.
    fn hide_ids(&self, value: &mut Value) {
        match value {
            Value::Array(rows) => rows.iter_mut().for_each(|row| self.hide_ids(row)),
            Value::Object(fields) => {
                for (key, field) in fields {
                    let names_session = key.ends_with("session_id") || key == "abandoned_session";
                    match field {
                        Value::String(id) if names_session && !self.is_visible(id) => {
                            *field = Value::Null;
                        }
                        field => self.hide_ids(field),
                    }
                }
            }
            _ => {}
        }
    }

    /// Keep the rows of `list` whose session is visible.
    fn keep(&self, list: Option<&mut Value>, key: &str) {
        match list {
            Some(Value::Array(rows)) => rows.retain(|row| match row.get(key) {
                Some(Value::String(id)) => self.is_visible(id),
                _ => false,
            }),
            Some(other) => *other = json!([]),
            None => {}
        }
    }

    /// Whether `event` may go to paired machines. Not for
    /// [`EventRule::LiveSession`], which needs [`changed_payload`].
    pub(crate) fn event_allowed(&self, event: &str, payload: &Value) -> bool {
        let text = |key: &str| payload.get(key).and_then(Value::as_str);
        match event_rule(event) {
            Some(EventRule::Open | EventRule::ReviewLink) => true,
            Some(EventRule::Session) => {
                let mut ids = ["chat_session_id", "session_id"]
                    .iter()
                    .filter_map(|key| text(key))
                    .peekable();
                ids.peek().is_some() && ids.all(|id| self.is_visible(id))
            }
            Some(EventRule::SessionRow) => self.require(text("id")).is_ok(),
            Some(EventRule::AgentTab) => {
                let session = payload
                    .get("tab_id")
                    .and_then(Value::as_i64)
                    .and_then(|id| self.tab_session(id));
                self.require(session.as_deref()).is_ok()
            }
            Some(EventRule::LiveSession) | None => false,
        }
    }

    fn attachment_session(&self, id: &str) -> Option<String> {
        self.db.chat_session_id_of_attachment(id).ok().flatten()
    }

    fn tab_session(&self, id: i64) -> Option<String> {
        self.db.chat_session_id_of_terminal_tab(id).ok().flatten()
    }

    fn run_session(&self, id: &str) -> Option<String> {
        let run = self.db.get_factory_run(id).ok().flatten()?;
        run.chat_session_id
    }

    /// The routines and wakeups called `id_or_name`. One may be named like
    /// another's id, and a delete takes both. Empty for an unknown id.
    fn routines(&self, id_or_name: &str) -> Result<Vec<ScheduledTask>, String> {
        let tasks = self.db.list_agent_scheduled_tasks();
        let mut tasks = tasks.map_err(|_| NOT_FOUND)?;
        tasks.retain(|t| t.id == id_or_name || t.name.as_deref() == Some(id_or_name));
        Ok(tasks)
    }

    /// One that opens a new session each time is for paired machines only
    /// when it came from one.
    fn require_routine(&self, task: &ScheduledTask) -> Result<(), String> {
        match &task.chat_session_id {
            None if task.remote_sender.is_some() => Ok(()),
            session => self.require(session.as_deref()),
        }
    }
}

/// Take the state of a review out of a link when its session is private: when
/// somebody works there and how it went is not for others.
pub(crate) fn hide_review(link: &mut Value, is_visible: impl FnOnce(&str) -> bool) {
    let Some(link) = link.as_object_mut() else {
        return;
    };
    let run = link.get("review_run").filter(|run| !run.is_null());
    let session = run.map(|run| run["chat_session_id"].as_str());
    if session.is_some_and(|id| !id.is_some_and(is_visible)) {
        link.remove("review_run");
    }
}

/// The `claude-session-changed` payload for paired machines: the live session
/// while it is shared, and a last short one when sharing stops. `was_visible`
/// says whether they knew the session; if not, they learn nothing.
pub(crate) fn changed_payload(payload: &Value, shared: bool, was_visible: bool) -> Option<Value> {
    if shared {
        return Some(payload.clone());
    }
    was_visible.then(|| {
        json!({
            "chat_session_id": payload.get("chat_session_id"),
            "workspace_id": payload.get("workspace_id"),
            "shared": false,
        })
    })
}

#[cfg(test)]
#[path = "remote_gate_tests.rs"]
mod tests;
