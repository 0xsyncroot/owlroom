//! Puts the sharing gate ([`crate::remote_gate`]) in front of everything the
//! "Share this machine" host does for paired machines.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use owlroom::claude_sessions::ClaudeSessions;
use owlroom::db::Database;
use owlroom::rpc::RpcError;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::commands::agent_backends::session_runs_other_harness;
use crate::commands::claude_session::machine_name;
use crate::remote_gate::{
    ATTACHMENT_KEYS, CLAUDE_SESSION_CHANGED, EventRule, Gate, MethodRule, NOT_FOUND, SESSION_KEYS,
    changed_payload, event_rule, hide_review,
};
use crate::state::AppState;

/// Agent output arrives many times a second; which agent a session runs
/// hardly ever changes.
const HARNESS_CACHE: Duration = Duration::from_secs(1);

/// The session an agent credential belongs to.
type Credentials = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub(crate) struct Share {
    db_path: PathBuf,
    sessions: Arc<ClaudeSessions>,
    credentials: Credentials,
    /// Sessions paired machines have been told about.
    told: Mutex<HashSet<String>>,
    harness: Mutex<HashMap<String, (Instant, bool)>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn rpc_error(message: String) -> RpcError {
    RpcError {
        code: -1,
        message,
        data: None,
    }
}

impl Share {
    pub(crate) fn new(app: AppHandle) -> Self {
        let state = app.state::<AppState>();
        let (db_path, sessions) = (state.db_path.clone(), state.claude_sessions.clone());
        let credentials = move |auth: &str| app.state::<AppState>().child_auth.session_for(auth);
        Self::over(db_path, sessions, Box::new(credentials))
    }

    fn over(db_path: PathBuf, sessions: Arc<ClaudeSessions>, credentials: Credentials) -> Self {
        let live = sessions.list().into_iter();
        let shared = live.filter(|session| session.shared);
        Self {
            told: Mutex::new(shared.map(|session| session.chat_session_id).collect()),
            harness: Mutex::default(),
            db_path,
            sessions,
            credentials,
        }
    }

    fn with_gate<T>(&self, ask: impl FnOnce(&Gate<'_>) -> T) -> Result<T, String> {
        let db = Database::open(&self.db_path).map_err(|e| e.to_string())?;
        Ok(ask(&Gate {
            db: &db,
            is_shared: &|id| self.sessions.is_shared(id),
            runs_claude: &|id| self.sessions.get(id).is_some(),
            session_for_credential: &self.credentials,
        }))
    }

    /// Answer one request of a paired machine with `work`, which only runs
    /// when the gate lets the request in.
    pub(crate) async fn serve<W: Future<Output = Result<Value, RpcError>>>(
        &self,
        method: &str,
        params: Value,
        work: impl FnOnce(Value) -> W,
    ) -> Result<Value, RpcError> {
        let rule = self.admit(method, &params)?;
        let before = self.sessions_before(rule).map_err(rpc_error)?;
        let named = names_in(rule, &params);
        let mut result = work(params).await?;
        // Sharing may have ended while it was read.
        if let Some(named) = named.filter(|_| !result.is_null()) {
            self.admit(method, &named)?;
        }
        self.settle(rule, &before, &mut result)?;
        Ok(result)
    }

    /// Whether `method` may run, before it does.
    fn admit(&self, method: &str, params: &Value) -> Result<MethodRule, RpcError> {
        self.with_gate(|gate| gate.admit(method, params))
            .and_then(|admitted| admitted)
            .map_err(rpc_error)
    }

    /// The sessions there are before a call that may replace one.
    fn sessions_before(&self, rule: MethodRule) -> Result<HashSet<String>, String> {
        if rule != MethodRule::Replaces {
            return Ok(HashSet::new());
        }
        let db = Database::open(&self.db_path).map_err(|e| e.to_string())?;
        db.chat_session_ids().map_err(|e| e.to_string())
    }

    /// Take out of an answer what stays private.
    fn settle(
        &self,
        rule: MethodRule,
        before: &HashSet<String>,
        result: &mut Value,
    ) -> Result<(), RpcError> {
        let next = (rule == MethodRule::Replaces).then(|| &result["id"]);
        if let Some(id) = next.and_then(Value::as_str) {
            if !before.contains(id) {
                // Whoever ended the last one goes on in its replacement.
                lock(&self.told).insert(id.to_string());
                self.sessions.set_shared(id, true);
            } else if !self.is_visible(id) {
                return Err(rpc_error(NOT_FOUND.into()));
            }
        }
        self.with_gate(|gate| gate.filter_result(rule, result))
            .map_err(rpc_error)
    }

    /// The payload of a local event as paired machines may see it.
    ///
    /// Runs inside the emitter's call. For [`CLAUDE_SESSION_CHANGED`] that is
    /// `ClaudeSessions` itself, so only the payload is looked at.
    pub(crate) fn outbound(&self, event: &str, mut payload: Value) -> Option<Value> {
        if event == CLAUDE_SESSION_CHANGED {
            let id = payload.get("chat_session_id")?.as_str()?.to_string();
            let shared = payload.get("shared").and_then(Value::as_bool) == Some(true);
            let mut told = lock(&self.told);
            let was_visible = if shared {
                !told.insert(id)
            } else {
                told.remove(&id)
            };
            if let Some(parent) = payload.get_mut("parent_session_id")
                && parent
                    .as_str()
                    .is_some_and(|id| !self.sessions.is_shared(id))
            {
                *parent = Value::Null;
            }
            return changed_payload(&payload, shared, was_visible);
        }
        let allowed = match event_rule(event)? {
            // Terminal output; needs no database.
            EventRule::Open => true,
            EventRule::ReviewLink => {
                hide_review(&mut payload, |id| self.is_visible(id));
                true
            }
            EventRule::Session => {
                let ids: Vec<&str> = ["chat_session_id", "session_id"]
                    .iter()
                    .filter_map(|key| payload.get(key).and_then(Value::as_str))
                    .collect();
                !ids.is_empty() && ids.into_iter().all(|id| self.is_visible(id))
            }
            _ => self
                .with_gate(|gate| {
                    gate.hide_parent(&mut payload);
                    gate.event_allowed(event, &payload)
                })
                .unwrap_or(false),
        };
        allowed.then_some(payload)
    }

    /// [`Gate::is_visible`] for a stream of events.
    fn is_visible(&self, id: &str) -> bool {
        if self.sessions.is_shared(id) {
            return true;
        }
        if self.sessions.get(id).is_some() {
            return false;
        }
        let known = lock(&self.harness).get(id).copied();
        if let Some((at, other)) = known
            && at.elapsed() < HARNESS_CACHE
        {
            return other;
        }
        let other =
            Database::open(&self.db_path).is_ok_and(|db| session_runs_other_harness(&db, id));
        let mut harness = lock(&self.harness);
        harness.retain(|_, (at, _)| at.elapsed() < HARNESS_CACHE);
        harness.insert(id.to_string(), (Instant::now(), other));
        other
    }
}

/// What a request says about the session or the folder it reads from, for a
/// second look.
fn names_in(rule: MethodRule, params: &Value) -> Option<Value> {
    let place: &[&str] = match rule {
        MethodRule::Session | MethodRule::Attachment => &[],
        MethodRule::LooksIntoWorkspace => &["workspace_id"],
        MethodRule::ReadsChanges => &["worktree_path"],
        _ => return None,
    };
    let mut named = serde_json::Map::new();
    for key in SESSION_KEYS.iter().chain(&ATTACHMENT_KEYS).chain(place) {
        if let Some(id) = params.get(key).filter(|id| id.is_string()) {
            named.insert(key.to_string(), id.clone());
        }
    }
    Some(Value::Object(named))
}

/// Say which machine lacks Claude Code: "not installed" alone would read as
/// the client's own.
pub(crate) fn for_paired_machine(message: String) -> String {
    let is_claude = owlroom::missing_cli::parse_err(&message) == Some("claude")
        || message == "Claude CLI is not installed.";
    if is_claude {
        return format!("Claude Code is not installed on {}", machine_name());
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote_gate::NO_NEW_SESSIONS;
    use serde_json::json;

    use crate::ipc::tests::{make_repo, make_workspace};

    struct World {
        _dir: tempfile::TempDir,
        db: Database,
        share: Share,
        private: String,
        shared: String,
        codex: String,
    }

    fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let db = Database::open(&path).unwrap();
        db.insert_repository(&make_repo("r1")).unwrap();
        db.insert_workspace(&make_workspace("w1", "r1")).unwrap();
        let session = || db.create_chat_session("w1").unwrap().id;
        let (private, shared, codex) = (session(), session(), session());
        db.set_app_setting(&format!("model_provider:{codex}"), "codex")
            .unwrap();
        let sessions = ClaudeSessions::new(false);
        sessions.set_shared(&shared, true);
        let share = Share::over(path, sessions, Box::new(|_| None));
        World {
            _dir: dir,
            db,
            share,
            private,
            shared,
            codex,
        }
    }

    impl World {
        /// The answer to a request whose handler answers `answer`, and
        /// whether the handler ran.
        async fn ask(
            &self,
            method: &str,
            params: Value,
            answer: Value,
        ) -> (Result<Value, String>, bool) {
            let mut ran = false;
            let served = self.share.serve(method, params, |_| {
                ran = true;
                async { Ok(answer) }
            });
            let served = served.await.map_err(|e| e.message);
            (served, ran)
        }
    }

    /// Nothing that shows or changes a private session reaches its handler.
    #[tokio::test]
    async fn a_refused_request_never_runs() {
        let w = world();
        for method in [
            "load_chat_history",
            "load_chat_history_page",
            "get_chat_session",
            "get_chat_snapshot",
            "load_completed_turns",
            "load_attachments_for_session",
            // Diff comments travel as a prompt, too.
            "send_chat_message",
            "steer_queued_chat_message",
            "stop_agent",
            "reset_agent_session",
            "rename_chat_session",
            "archive_chat_session",
            "open_claude_session",
            "write_claude_session",
            "resize_claude_session",
            "stop_claude_session",
            "list_claude_session_prompts",
            "list_claude_session_activity",
            "get_claude_session_overview",
            "get_claude_instructions",
            "open_claude_chat",
            "load_claude_chat",
            "load_claude_chat_file",
            "answer_claude_ask",
            "give_claude_answer",
            "answer_claude_question",
            "set_claude_permission_mode",
            "take_back_claude_message",
        ] {
            for id in [w.private.as_str(), "no-such-session"] {
                let params = json!({ "chat_session_id": id, "content": "x", "name": "x" });
                let asked = w.ask(method, params, json!("secret")).await;
                assert_eq!(asked, (Err(NOT_FOUND.into()), false), "{method}");
            }
            for id in [&w.shared, &w.codex] {
                let params = json!({ "chat_session_id": id });
                let (answer, ran) = w.ask(method, params, Value::Null).await;
                assert!(answer.is_ok() && ran, "{method}");
            }
        }
        for (method, params) in [
            ("load_attachment_data", json!({"attachment_id": "nope"})),
            (
                "set_claude_session_shared",
                json!({"chat_session_id": w.shared, "shared": true}),
            ),
            (
                "set_app_setting",
                json!({"key": "claude_open_mode", "value": "bypass"}),
            ),
            ("a_method_from_the_future", json!({})),
        ] {
            let (answer, ran) = w.ask(method, params, Value::Null).await;
            assert!(answer.is_err() && !ran, "{method}");
        }
    }

    #[tokio::test]
    async fn an_answer_that_was_read_while_shared_stays_here_afterwards() {
        let w = world();
        let read = |method: &'static str, answer: Value| {
            w.share.sessions.set_shared(&w.shared, true);
            let params = match method {
                "load_file_diff" => json!({ "worktree_path": "/tmp/w1", "file_path": "x" }),
                "load_diff_files" | "read_workspace_file" => json!({ "workspace_id": "w1" }),
                _ => json!({ "chat_session_id": w.shared, "content": "x" }),
            };
            let w = &w;
            async move {
                let served = w.share.serve(method, params, |_| async {
                    w.share.sessions.set_shared(&w.shared, false);
                    Ok(answer)
                });
                served.await.map_err(|e| e.message)
            }
        };
        let answer = read("load_chat_history", json!(["secret"])).await;
        assert_eq!(answer, Err(NOT_FOUND.into()));
        // Of the folder, when that was its last shared session.
        w.db.set_app_setting(&format!("model_provider:{}", w.codex), "anthropic")
            .unwrap();
        for method in ["load_file_diff", "load_diff_files", "read_workspace_file"] {
            let answer = read(method, json!({"text": "secret"})).await;
            assert_eq!(answer, Err(NOT_FOUND.into()), "{method}");
        }
        // What was done was done, and this tells nothing.
        assert_eq!(read("stop_agent", Value::Null).await, Ok(Value::Null));
    }

    #[tokio::test]
    async fn answers_leave_private_sessions_out() {
        let w = world();
        let rows = json!([{"id": w.private}, {"id": w.shared}, {"id": w.codex}]);
        let (answer, _) = w
            .ask("list_chat_sessions", json!({"workspace_id": "w1"}), rows)
            .await;
        assert_eq!(answer, Ok(json!([{"id": w.shared}, {"id": w.codex}])));

        let messages = json!({"last_messages": [
            {"chat_session_id": w.private, "content": "secret"},
            {"chat_session_id": w.shared, "content": "ok"},
        ], "last_prompts": [{"workspace_id": "w1", "text": "secret"}]});
        let (answer, _) = w.ask("load_initial_data", json!({}), messages).await;
        assert!(!answer.unwrap().to_string().contains("secret"));
    }

    /// They write in the sessions that are there, and open none by mistake.
    /// What somebody sets up on purpose, with a command, still may.
    #[tokio::test]
    async fn nobody_opens_a_session_by_hand_from_another_machine() {
        let w = world();
        let refused = (Err(NO_NEW_SESSIONS.to_string()), false);
        for method in [
            "create_chat_session",
            "create_workspace",
            "create_review_workspace",
        ] {
            let params = json!({"workspace_id": "w1", "chat_session_id": w.shared});
            let asked = w.ask(method, params, json!({"id": "new"})).await;
            assert_eq!(asked, refused, "{method}");
        }
        for method in [
            "schedule_wakeup",
            "routine.create",
            "factory_create",
            "factory_run_spawn",
            "factory_review_spawn",
        ] {
            let params = json!({"workspace_id": "w1", "create_new_session": true});
            let asked = w.ask(method, params, json!({})).await;
            assert_eq!(asked, (Ok(json!({})), true), "{method}");
        }
        // Their app knows it before somebody tries.
        let (data, _) = w.ask("load_initial_data", json!({}), json!({})).await;
        assert_eq!(data.unwrap()["may_open_sessions"], false);
    }

    /// Ending the last session of a place leaves a new one there. Whoever
    /// ended it can use that, and hears about it.
    #[tokio::test]
    async fn the_replacement_of_a_session_is_shared() {
        let w = world();
        let event = |w: &World, row: &Value| w.share.outbound("chat-session-created", row.clone());
        let work = |_| async {
            let made = w.db.create_chat_session("w1").unwrap();
            let row = json!({"id": made.id, "workspace_id": "w1"});
            let told = event(&w, &row);
            assert_eq!(told, None, "not before it is known who made it");
            Ok(row)
        };
        let params = json!({"chat_session_id": w.shared});
        let served = w.share.serve("archive_chat_session", params, work).await;
        let row = served.map_err(|e| e.message).unwrap();
        assert_eq!(event(&w, &row), Some(row.clone()));
    }

    /// Ending a session can answer with one that was there before. That lets
    /// nobody in.
    #[tokio::test]
    async fn an_answer_does_not_share_a_session_that_was_there() {
        let w = world();
        let end = |answer: Value| {
            let params = json!({"chat_session_id": w.shared});
            w.ask("archive_chat_session", params, answer)
        };
        let (answer, _) = end(json!({"id": w.private})).await;
        assert_eq!(answer, Err(NOT_FOUND.into()));
        assert!(!w.share.sessions.is_shared(&w.private));
        for known in [&w.shared, &w.codex] {
            let known = json!({"id": known, "name": "x"});
            assert_eq!(end(known.clone()).await.0, Ok(known));
        }
        assert!(!w.share.sessions.is_shared(&w.codex));
        assert_eq!(end(Value::Null).await.0, Ok(Value::Null));
    }

    #[test]
    fn events_of_private_sessions_stay_home() {
        let w = world();
        for &event in crate::remote_host::FORWARDED_EVENTS {
            if event_rule(event) != Some(EventRule::Session) {
                continue;
            }
            let sent = |id: &str| {
                let payload = json!({"chat_session_id": id, "workspace_id": "w1"});
                w.share.outbound(event, payload).is_some()
            };
            assert!(!sent(&w.private), "{event}");
            assert!(!sent("no-such-session"), "{event}");
            assert!(sent(&w.shared) && sent(&w.codex), "{event}");
        }
    }

    #[test]
    fn a_review_link_goes_out_without_a_private_review() {
        let w = world();
        let link = |id: &str| json!({"url": "u", "review_run": {"chat_session_id": id}});
        let sent = |id: &str| w.share.outbound("workspace-scm-link-updated", link(id));
        assert_eq!(sent(&w.private), Some(json!({"url": "u"})));
        assert_eq!(sent(&w.shared), Some(link(&w.shared)));
        assert_eq!(sent(&w.codex), Some(link(&w.codex)));
    }

    #[test]
    fn the_end_of_sharing_is_told_once_to_those_who_knew() {
        let w = world();
        let live = |shared: bool| {
            json!({"chat_session_id": w.private, "workspace_id": "w1", "shared": shared,
                "viewers": [{"name": "Mai"}]})
        };
        let send = |shared| w.share.outbound(CLAUDE_SESSION_CHANGED, live(shared));
        assert_eq!(send(false), None, "they never knew it");
        assert_eq!(send(true), Some(live(true)));
        let last = json!({"chat_session_id": w.private, "workspace_id": "w1", "shared": false});
        assert_eq!(send(false), Some(last));
        assert_eq!(send(false), None);
    }

    #[test]
    fn a_missing_claude_names_the_machine_that_lacks_it() {
        let named = format!("Claude Code is not installed on {}", machine_name());
        for raw in [
            owlroom::missing_cli::format_err("claude"),
            "Claude CLI is not installed.".to_string(),
        ] {
            assert_eq!(for_paired_machine(raw), named);
        }
        let other = "Workspace not found".to_string();
        assert_eq!(for_paired_machine(other.clone()), other);
    }
}
