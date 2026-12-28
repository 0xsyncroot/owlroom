//! In-process host for "Share this machine".
//!
//! The WSS transport, pairing, and TLS come from `owlroom-server`; request
//! handling and events come from this app. Remote clients therefore drive
//! the same command core (and the same live agent sessions) as the local
//! window, instead of a second agent runtime in a child process.
//!
//! Wire protocol: method names and snake_case params match the standalone
//! server (`src-server/src/handler.rs`), so a client behaves the same
//! against a desktop host and a headless one. Methods not handled here fall
//! through to the CLI's IPC dispatch (`ipc::dispatch_remote`).

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tauri::{AppHandle, EventId, Listener, Manager};
use tokio::sync::broadcast;

use owlroom::claude_sessions::team::Personal;
use owlroom::claude_sessions::{OutSink, Viewer};
use owlroom::db::Database;
use owlroom::model::Person;
use owlroom::rpc::RpcError;
use owlroom_server::RpcHost;

use crate::commands::chat::native::sent_by;
use crate::remote_share::{Share, for_paired_machine, rpc_error};
use crate::state::AppState;

/// Local Tauri events re-broadcast to paired clients. Each carries the
/// workspace / session / PTY ID a client needs to route it.
pub(crate) const FORWARDED_EVENTS: &[&str] = &[
    "agent-stream",
    "subagent-run-updated",
    "subagent-control-resolved",
    "subagent-runs-invalidated",
    // argv is stripped in `outbound_envelope`.
    owlroom::process_watch::EVENT_NAME,
    // command reduced to its program, log_path dropped, in `outbound_envelope`.
    crate::commands::chat::child_runs::CHILD_RUN_UPDATED_EVENT,
    "agent-permission-prompt",
    "agent-background-task",
    "agent-task-output",
    "agent-attachment-created",
    "agent-conclusion-created",
    "checkpoint-created",
    "chat-turn-started",
    "chat-turn-settings",
    "chat-system-message",
    "chat-session-created",
    "session-renamed",
    "workspace-renamed",
    "workspaces-changed",
    crate::commands::review_workspace::LINK_UPDATED_EVENT,
    "workspace_env_progress",
    "workflow-activity-status",
    "pty-output",
    "pty-exit",
    // The factory board's refresh signal; `{factory_id}`.
    "factory-updated",
    crate::remote_gate::CLAUDE_SESSION_CHANGED,
    owlroom::claude_sessions::activity::ACTIVITY_EVENT,
    owlroom::claude_sessions::overview::OVERVIEW_EVENT,
];

/// Capacity of the outbound event bus. Matches the standalone server.
const EVENT_CHANNEL_CAPACITY: usize = 4096;

pub struct TauriRpcHost {
    app: AppHandle,
    events: broadcast::Sender<Value>,
    listeners: Mutex<Vec<EventId>>,
    share: Arc<Share>,
}

impl TauriRpcHost {
    /// Create the host and start mirroring [`FORWARDED_EVENTS`] onto its
    /// event bus. Call [`Self::detach`] when the server stops.
    pub fn attach(app: AppHandle) -> Arc<Self> {
        let events = broadcast::channel(EVENT_CHANNEL_CAPACITY).0;
        let share = Arc::new(Share::new(app.clone()));
        let host = Arc::new(Self {
            share: share.clone(),
            app: app.clone(),
            events: events.clone(),
            listeners: Mutex::new(Vec::new()),
        });
        let mut ids = Vec::with_capacity(FORWARDED_EVENTS.len());
        for &name in FORWARDED_EVENTS {
            let tx = events.clone();
            let share = share.clone();
            ids.push(app.listen_any(name, move |event| {
                let Some(mut envelope) = outbound_envelope(name, event.payload()) else {
                    return;
                };
                if let Some(payload) = share.outbound(name, envelope["payload"].take()) {
                    envelope["payload"] = payload;
                    let _ = tx.send(envelope);
                }
            }));
        }
        if let Ok(mut listeners) = host.listeners.lock() {
            *listeners = ids;
        }
        host
    }

    /// Stop mirroring local events.
    pub fn detach(&self) {
        let ids = match self.listeners.lock() {
            Ok(mut listeners) => std::mem::take(&mut *listeners),
            Err(_) => return,
        };
        for id in ids {
            self.app.unlisten(id);
        }
    }

    fn state(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }
}

/// Build the `{"event", "payload"}` envelope for a local event, or `None`
/// when it shouldn't leave this machine.
///
/// Events that arrived *from* another machine (the desktop client tags them
/// with `remote_connection_id`) are dropped: re-broadcasting them would
/// loop when two machines are paired with each other.
fn outbound_envelope(name: &str, raw_payload: &str) -> Option<Value> {
    let mut payload: Value = serde_json::from_str(raw_payload).ok()?;
    if payload.get("remote_connection_id").is_some() {
        return None;
    }
    // The mobile client reads `session_id` on agent-stream; the desktop
    // reads `chat_session_id`. Same aliasing as the standalone server.
    if name == "agent-stream"
        && let Some(obj) = payload.as_object_mut()
        && let Some(id) = obj.get("chat_session_id").cloned()
    {
        obj.entry("session_id").or_insert(id);
    }
    if name == owlroom::process_watch::EVENT_NAME {
        owlroom::process_watch::redact_for_remote(&mut payload);
    }
    if name == owlroom::claude_sessions::activity::ACTIVITY_EVENT {
        owlroom::claude_sessions::activity::redact_for_remote(&mut payload);
    }
    if name == crate::commands::chat::child_runs::CHILD_RUN_UPDATED_EVENT {
        owlroom::child_run::remote::redact_for_remote(&mut payload);
    }
    Some(json!({ "event": name, "payload": payload }))
}

fn str_param(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .map(String::from)
        .ok_or_else(|| format!("missing {key}"))
}

fn chat_session_param(params: &Value) -> Result<String, String> {
    str_param(params, "chat_session_id").or_else(|_| str_param(params, "session_id"))
}

fn u64_param(params: &Value, key: &str) -> Result<u64, String> {
    params
        .get(key)
        .and_then(|v| v.as_u64())
        .ok_or_else(|| format!("missing {key}"))
}

fn u16_param_or(params: &Value, key: &str, default: u16) -> u16 {
    params
        .get(key)
        .and_then(|v| v.as_u64())
        .and_then(|n| u16::try_from(n).ok())
        .unwrap_or(default)
}

fn to_value<T: serde::Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

#[async_trait::async_trait]
impl RpcHost for TauriRpcHost {
    async fn dispatch(&self, method: &str, mut params: Value) -> Result<Value, String> {
        use crate::commands;

        let app = &self.app;
        match method {
            "load_initial_data" => to_value(commands::data::load_initial_data(self.state()).await?),
            "load_chat_history" => to_value(
                commands::chat::send::load_chat_history(chat_session_param(&params)?, self.state())
                    .await?,
            ),
            "load_diff_files" => to_value(
                commands::diff::load_diff_files(str_param(&params, "workspace_id")?, self.state())
                    .await?,
            ),
            "load_file_diff" => to_value(
                commands::diff::load_file_diff(
                    str_param(&params, "worktree_path")?,
                    str_param(&params, "merge_base")?,
                    str_param(&params, "file_path")?,
                    params
                        .get("diff_layer")
                        .and_then(|v| v.as_str())
                        .map(String::from),
                )
                .await?,
            ),
            "load_commit_file_diff" => to_value(
                commands::diff::load_commit_file_diff(
                    str_param(&params, "worktree_path")?,
                    str_param(&params, "commit_hash")?,
                    str_param(&params, "file_path")?,
                )
                .await?,
            ),
            "prepare_cross_harness_migration" => {
                commands::chat::lifecycle::prepare_cross_harness_migration(
                    chat_session_param(&params)?,
                    app.clone(),
                    self.state(),
                )
                .await?;
                Ok(json!(null))
            }
            "read_plan_file" => {
                let path = str_param(&params, "path")?;
                to_value(self.state().claude_sessions.read_shared_plan(&path).await?)
            }
            "restore_workspace" => {
                let id = str_param(&params, "workspace_id")?;
                let worktree_path =
                    commands::workspace::restore_workspace(id, app.clone(), self.state()).await?;
                Ok(json!({ "worktree_path": worktree_path }))
            }
            "submit_agent_approval" => {
                commands::chat::interaction::submit_agent_approval(
                    chat_session_param(&params)?,
                    str_param(&params, "tool_use_id")?,
                    params
                        .get("approved")
                        .and_then(|v| v.as_bool())
                        .ok_or("missing approved")?,
                    params
                        .get("reason")
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    params
                        .get("option_id")
                        .or_else(|| params.get("optionId"))
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    app.clone(),
                    self.state(),
                )
                .await?;
                Ok(json!(null))
            }
            "list_chat_child_processes" => {
                let watch = app.state::<owlroom::process_watch::ChildProcessWatch>();
                let mut value = to_value(watch.snapshot(&chat_session_param(&params)?))?;
                owlroom::process_watch::redact_for_remote(&mut value);
                Ok(value)
            }
            "list_child_runs" => {
                commands::chat::child_runs::remote_list(app, &chat_session_param(&params)?)
            }
            "request_child_run_stop" => commands::chat::child_runs::remote_request_stop(
                app,
                &chat_session_param(&params)?,
                &str_param(&params, "id")?,
            ),
            "spawn_pty" => self.spawn_pty(&params).await,
            "write_pty" => {
                let data: Vec<u8> = params
                    .get("data")
                    .cloned()
                    .map(serde_json::from_value)
                    .transpose()
                    .map_err(|e| format!("invalid data: {e}"))?
                    .unwrap_or_default();
                crate::pty::write_pty(u64_param(&params, "pty_id")?, data, self.state()).await?;
                Ok(json!(null))
            }
            "resize_pty" => {
                crate::pty::resize_pty(
                    u64_param(&params, "pty_id")?,
                    u16_param_or(&params, "cols", 80),
                    u16_param_or(&params, "rows", 24),
                    self.state(),
                )
                .await?;
                Ok(json!(null))
            }
            "close_pty" => {
                crate::pty::close_pty(u64_param(&params, "pty_id")?, self.state()).await?;
                Ok(json!(null))
            }
            _ if owlroom::workspace_files::METHODS.contains(&method) => {
                let id = str_param(&params, "workspace_id")?;
                let folder =
                    commands::files::workspace_ops::resolve_worktree_path(&id, &self.state())?;
                owlroom::workspace_files::serve(method, folder.as_ref(), &params).await
            }
            _ => {
                // The standalone server's `create_workspace` takes
                // `repository_id`; the IPC handler takes `repo_id`.
                if matches!(method, "create_workspace" | "create_review_workspace")
                    && params.get("repo_id").is_none()
                    && let Some(repo_id) = params.get("repository_id").cloned()
                    && let Some(obj) = params.as_object_mut()
                {
                    obj.insert("repo_id".into(), repo_id);
                }
                crate::ipc::dispatch_remote(app, method, &params).await
            }
        }
    }

    /// A request without a known sender. [`Self::serve`] has the gate.
    async fn dispatch_rpc(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        self.serve(method, params, Viewer::new("paired", "Paired machine", ""))
            .await
    }

    async fn dispatch_as(
        &self,
        method: &str,
        params: Value,
        sender: Viewer,
    ) -> Result<Value, RpcError> {
        self.serve(method, params, sender).await
    }

    async fn claude_call(
        &self,
        method: &str,
        params: Value,
        viewer: Viewer,
        out: OutSink,
    ) -> Result<Value, RpcError> {
        let sessions = self.state().claude_sessions.clone();
        let work = |params: Value| async move {
            sessions
                .rpc(method, &params, &viewer, &out, true)
                .await
                .unwrap_or_else(|| Err(format!("Unknown method: {method}")))
                .map_err(|message| rpc_error(for_paired_machine(message)))
        };
        let result = self.share.serve(method, params, work).await?;
        Ok(result)
    }

    async fn viewer_left(&self, viewer_id: &str) {
        self.state().claude_sessions.viewer_left(viewer_id);
    }

    fn viewer_joined(&self, viewer: Viewer) -> Viewer {
        self.state().claude_sessions.viewer_joined(viewer)
    }

    fn personal(&self, viewer: &Viewer, event: &Value) -> Personal {
        self.state().claude_sessions.personal(viewer, event)
    }

    fn team_events(&self) -> Option<broadcast::Receiver<Value>> {
        Some(self.state().claude_sessions.team_events())
    }

    fn person_left(&self, pairing: &str) {
        self.state().claude_sessions.left_for_good(pairing);
    }

    fn expect_people(&self, people: Vec<(Viewer, String)>) {
        self.state().claude_sessions.expect_people(people);
    }

    fn person_renamed(&self, pairing: &str, now: &Person) -> Option<Person> {
        self.state().claude_sessions.person_renamed(pairing, now)
    }

    fn person_idle(&self, viewer_id: &str, is_idle: bool) {
        let state = self.state();
        state.claude_sessions.person_idle(viewer_id, is_idle);
    }

    fn room_closed(&self) {
        self.state().claude_sessions.room_closed();
    }

    async fn pairing_removed(&self, pairing: &str) {
        self.person_left(pairing);
        if let Err(e) = crate::commands::scheduling::end_pairing(&self.app, Some(pairing)) {
            tracing::warn!(target: "owlroom::remote", "tasks of a removed pairing: {e}");
        }
    }

    fn subscribe(&self) -> broadcast::Receiver<Value> {
        self.events.subscribe()
    }
}

impl TauriRpcHost {
    /// The gate for paired machines: every request that is not a
    /// [`RpcHost::claude_call`] comes through here.
    async fn serve(&self, method: &str, params: Value, sender: Viewer) -> Result<Value, RpcError> {
        // On the heap: each layer around it held a copy on the stack, and a
        // dev build ran out of stack at the first request.
        let work = |params| sent_by(sender, Box::pin(self.run(method, params)));
        self.share.serve(method, params, work).await
    }

    /// Factory methods keep their `{code, message}` error, as over the
    /// local IPC; everything else is [`RpcHost::dispatch`].
    async fn run(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        use crate::commands::factory::ipc as factory_ipc;
        if let Some(result) = factory_ipc::dispatch(&self.app, method, &params).await {
            return result.map_err(factory_ipc::rpc_error);
        }
        self.dispatch(method, params)
            .await
            .map_err(|message| rpc_error(for_paired_machine(message)))
    }

    /// Open a shell in a workspace. Params: `workspace_id`, optional `cwd`
    /// (defaults to the worktree), `rows`, `cols`. Returns `{"pty_id"}`;
    /// output arrives as `pty-output` events.
    async fn spawn_pty(&self, params: &Value) -> Result<Value, String> {
        let workspace_id = str_param(params, "workspace_id")?;
        let (workspace, repo) = {
            let db = Database::open(&self.state().db_path).map_err(|e| e.to_string())?;
            let workspace = db
                .list_workspaces()
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|w| w.id == workspace_id)
                .ok_or("Workspace not found")?;
            let repo = db
                .get_repository(&workspace.repository_id)
                .map_err(|e| e.to_string())?
                .ok_or("Repository not found")?;
            (workspace, repo)
        };
        let worktree_path = workspace
            .worktree_path
            .clone()
            .ok_or("Workspace has no worktree")?;
        let cwd = params
            .get("cwd")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| worktree_path.clone());
        let default_branch = match repo.base_branch.clone() {
            Some(branch) => branch,
            None => owlroom::git::default_branch(&repo.path, repo.default_remote.as_deref())
                .await
                .unwrap_or_else(|_| "main".into()),
        };

        let pty_id = crate::pty::spawn_pty(
            cwd,
            workspace.name.clone(),
            workspace.id.clone(),
            repo.path.clone(),
            default_branch,
            owlroom::workspace_sync::branch_of(&workspace),
            Default::default(),
            self.app.clone(),
            self.state(),
        )
        .await?;
        let _ = crate::pty::resize_pty(
            pty_id,
            u16_param_or(params, "cols", 80),
            u16_param_or(params, "rows", 24),
            self.state(),
        )
        .await;
        Ok(json!({ "pty_id": pty_id }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outbound_envelope_aliases_session_id_on_agent_stream() {
        let env = outbound_envelope(
            "agent-stream",
            r#"{"workspace_id":"w","chat_session_id":"c","event":{}}"#,
        )
        .unwrap();
        assert_eq!(env["event"], "agent-stream");
        assert_eq!(env["payload"]["chat_session_id"], "c");
        assert_eq!(env["payload"]["session_id"], "c");
    }

    #[test]
    fn outbound_envelope_drops_events_relayed_from_another_machine() {
        assert!(
            outbound_envelope(
                "agent-stream",
                r#"{"chat_session_id":"c","remote_connection_id":"peer"}"#
            )
            .is_none()
        );
    }

    #[test]
    fn paired_clients_get_factory_updates() {
        assert!(FORWARDED_EVENTS.contains(&"factory-updated"));
        let env = outbound_envelope("factory-updated", r#"{"factory_id":"f1"}"#).unwrap();
        assert_eq!(
            env,
            json!({"event": "factory-updated", "payload": {"factory_id": "f1"}})
        );
    }

    /// A factory refusal reaches a paired client as the IPC shape: the
    /// message, plus `{code, message}` in `data`.
    #[test]
    fn factory_errors_keep_their_code_for_paired_clients() {
        let err = crate::commands::factory::manage::CommandError::new("not_found", "no factory");
        let wire = owlroom_server::handler::rpc_envelope_with_data(
            json!(7),
            Err(crate::commands::factory::ipc::rpc_error(err)),
        );
        assert_eq!(
            wire,
            json!({"id": 7, "error": {
                "code": -1,
                "message": "no factory",
                "data": {"code": "not_found", "message": "no factory"},
            }})
        );
    }

    /// `run` sends factory methods to the factory module before
    /// anything else, so their errors are never flattened to a string.
    #[test]
    fn factory_methods_are_dispatched_with_their_error_shape() {
        let src = include_str!("remote_host.rs");
        let body = &src[src.find("async fn run(").unwrap()..];
        let factory = body
            .find("factory_ipc::dispatch(&self.app, method, &params)")
            .unwrap();
        let mapped = body.find("result.map_err(factory_ipc::rpc_error)").unwrap();
        let rest = body.find("self.dispatch(method, params)").unwrap();
        assert!(factory < mapped && mapped < rest);
    }

    /// Every way in goes through `Share::serve`, which has the gate and its
    /// tests. The transport's own `close_pty` clean-up is the only direct
    /// `dispatch`.
    #[test]
    fn every_request_passes_the_gate() {
        let src = include_str!("remote_host.rs");
        let src = &src[..src.find("#[cfg(test)]").unwrap()];
        for (entry, gate) in [
            ("async fn dispatch_rpc(", "self.serve("),
            ("async fn dispatch_as(", "self.serve("),
            ("async fn serve(", "self.share.serve(method, params, work)"),
            (
                "async fn claude_call(",
                "self.share.serve(method, params, work)",
            ),
        ] {
            let body = &src[src.find(entry).unwrap()..];
            let body = &body[..body.find("\n    }\n").unwrap()];
            assert!(body.contains(gate), "{entry}");
        }
        assert_eq!(src.matches("self.run(").count(), 1, "only behind the gate");
        assert_eq!(src.matches("self.dispatch(").count(), 1, "only from `run`");
    }

    /// A dev build of the host crashed when another machine asked for
    /// anything: about 2 MB of stack, which is all that a worker has.
    #[test]
    fn a_request_does_not_travel_on_the_stack() {
        let src = include_str!("remote_host.rs");
        let src = &src[..src.find("#[cfg(test)]").unwrap()];
        assert!(src.contains("Box::pin(self.run(method, params))"));
    }

    #[test]
    fn outbound_envelope_strips_child_process_argv() {
        let env = outbound_envelope(
            owlroom::process_watch::EVENT_NAME,
            r#"{"chat_session_id":"c","sampled_at":1,"processes":[{"pid":2,"ppid":1,"name":"claude","argv_summary":"claude -p --key=secret","agent_cli":"claude","started_at_ms":null}]}"#,
        )
        .unwrap();
        assert!(!env.to_string().contains("secret"));
        assert!(env["payload"]["processes"][0].get("argv_summary").is_none());
        assert_eq!(env["payload"]["processes"][0]["agent_cli"], "claude");
    }

    #[test]
    fn outbound_envelope_keeps_the_pairings_of_the_history_here() {
        let env = outbound_envelope(
            owlroom::claude_sessions::activity::ACTIVITY_EVENT,
            r#"{"chat_session_id":"c","entry":{"id":"m1","text":"go","pairing":"a1b2"}}"#,
        )
        .unwrap();
        assert_eq!(
            env["payload"],
            json!({"chat_session_id": "c", "entry": {"id": "m1", "text": "go"}})
        );
    }

    #[test]
    fn outbound_envelope_leaves_other_events_untouched() {
        let env = outbound_envelope("pty-exit", r#"{"pty_id":3}"#).unwrap();
        assert_eq!(env, json!({"event": "pty-exit", "payload": {"pty_id": 3}}));
    }

    #[test]
    fn outbound_envelope_reduces_child_runs_to_their_program() {
        let env = outbound_envelope(
            crate::commands::chat::child_runs::CHILD_RUN_UPDATED_EVENT,
            r#"{"id":"r1","session_id":"c","name":"review","command":"/usr/local/bin/claude -p --api-key=s3cret","harness":"claude","pid":42,"status":"running","exit_code":null,"summary":null,"log_path":"/Users/me/Library/owlroom/child-runs/r1.log","started_at":"t","updated_at":"t","finished_at":null,"stop_requested":false}"#,
        )
        .unwrap();
        assert!(!env.to_string().contains("s3cret"));
        assert!(!env.to_string().contains("child-runs"));
        assert_eq!(env["payload"]["command"], "claude");
        assert!(env["payload"].get("log_path").is_none());
        assert_eq!(env["payload"]["session_id"], "c");
        assert_eq!(env["payload"]["status"], "running");
    }

    #[test]
    fn child_run_updates_are_forwarded_to_paired_clients() {
        assert!(
            FORWARDED_EVENTS.contains(&crate::commands::chat::child_runs::CHILD_RUN_UPDATED_EVENT)
        );
    }
}
