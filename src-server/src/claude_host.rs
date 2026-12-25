//! The native Claude sessions of the standalone server: how to start `claude`
//! for a chat session, and how prompts from clients reach it. The sessions
//! themselves live in `owlroom::claude_sessions`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError, Weak};
use std::time::{Duration, Instant};

use owlroom::agent::{AgentSettings, FileAttachment};
use owlroom::agent_backend::{AgentBackendConfig, AgentBackendRuntime, AgentBackendRuntimeHarness};
use owlroom::claude_sessions::activity::{ACTIVITY_EVENT, Activity};
use owlroom::claude_sessions::{
    self as native, ActivityState, ClaudeHost, ClaudeSessions, LiveSession, NOT_CLAUDE, NOT_FOUND,
    NativeClaudeParams, NativeCommand, OPEN_MODE_SETTING, OpenMode, Viewer,
};
use owlroom::db::Database;
use owlroom::env::WorkspaceEnv;
use owlroom::factory::orchestration::session_info;
use owlroom::model::{ChatSession, Repository, SessionStatus, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::handler;
use crate::ws::ServerState;

/// A launch that began this long ago has failed.
const LAUNCH_TIME: Duration = Duration::from_secs(120);

/// A prompt that asks for less than the running process may do.
const MORE_ALLOWED: &str = "Claude already runs in this session with more permissions than this prompt asks for. \
     Stop the session first, then send it again.";

/// The part of [`ServerState`] that belongs to the Claude sessions.
pub struct ServerClaude {
    sessions: Arc<ClaudeSessions>,
    attached: Once,
    launches: Mutex<Launches>,
}

impl Default for ServerClaude {
    fn default() -> Self {
        Self {
            // The server has no window: whoever is paired may see them all.
            sessions: ClaudeSessions::new(true),
            attached: Once::new(),
            launches: Mutex::default(),
        }
    }
}

impl ServerClaude {
    /// For stopping. To start one, use [`sessions`].
    pub fn sessions(&self) -> &Arc<ClaudeSessions> {
        &self.sessions
    }

    /// What `lead` opens may do no more than `lead` itself.
    fn opened_by(&self, id: &str, lead: &str) {
        let mut launches = self.launches();
        let limits = launches.limits.get(lead).map(|(limits, _)| limits.clone());
        if let Some(limits) = limits.filter(|limits| *limits != Limits::default()) {
            let choice = Choice {
                level: limits.level,
                plan_mode: limits.plan_mode,
                ..Choice::default()
            };
            launches.chosen.insert(id.into(), choice);
        }
    }

    fn launches(&self) -> MutexGuard<'_, Launches> {
        self.launches.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The Claude sessions of this server, ready to start one.
pub fn sessions(state: &Arc<ServerState>) -> &Arc<ClaudeSessions> {
    let claude = &state.claude;
    claude.attached.call_once(|| {
        claude.sessions.set_host(Arc::new(Host {
            state: Arc::downgrade(state),
        }));
    });
    &claude.sessions
}

/// What the sender of one prompt chose on purpose. Everything else is up to
/// the CLI's own settings on this machine.
#[derive(Debug, Clone, Default, PartialEq)]
struct Choice {
    model: Option<String>,
    effort: Option<String>,
    plan_mode: bool,
    level: Option<String>,
}

/// What a process may not do.
#[derive(Debug, Clone, Default, PartialEq)]
struct Limits {
    level: Option<String>,
    plan_mode: bool,
}

impl Limits {
    /// Whether a process started with `self` is as restricted as `wanted`.
    fn covers(&self, wanted: &Self) -> bool {
        (wanted.level.is_none() || wanted.level == self.level)
            && (!wanted.plan_mode || self.plan_mode)
    }
}

#[derive(Default)]
struct Launches {
    /// Left by a prompt for the launch it is about to cause.
    chosen: HashMap<String, Choice>,
    /// Limits of the last launch, and when it began.
    limits: HashMap<String, (Limits, Instant)>,
}

impl Launches {
    /// Fails when a process that runs, or is starting right now, may do more
    /// than `wanted`: the prompt must not reach it.
    fn choose(
        &mut self,
        id: &str,
        choice: Choice,
        wanted: &Limits,
        runs: bool,
    ) -> Result<(), String> {
        let current = match self.limits.get(id) {
            Some((limits, began)) if runs || began.elapsed() < LAUNCH_TIME => Some(limits.clone()),
            _ => runs.then(Limits::default),
        };
        if current.is_some_and(|limits| !limits.covers(wanted)) {
            return Err(MORE_ALLOWED.into());
        }
        if !runs {
            self.chosen.insert(id.into(), choice);
        }
        Ok(())
    }

    /// A launch begins. In one step with [`Self::choose`]: a prompt either
    /// leaves its choice in time or sees what the launch may do.
    fn begin(&mut self, id: &str, db: &Database) -> Result<Choice, String> {
        let choice = self.chosen.remove(id).unwrap_or_default();
        let limits = limits_of(db, id, &choice)?;
        self.limits.insert(id.into(), (limits, Instant::now()));
        Ok(choice)
    }
}

/// The limits of `choice` in this session. A reviewer's session is capped,
/// whatever was asked for.
fn limits_of(db: &Database, id: &str, choice: &Choice) -> Result<Limits, String> {
    let requested = choice.level.as_deref();
    let info = session_info(db, id).map_err(text)?;
    Ok(Limits {
        level: info.level_cap(requested).or(requested).map(str::to_string),
        plan_mode: choice.plan_mode,
    })
}

#[derive(Deserialize)]
struct Attachment {
    filename: String,
    media_type: Option<String>,
    data_base64: String,
}

/// The `send_chat_message` and `steer_queued_chat_message` requests.
#[derive(Deserialize)]
struct Prompt {
    content: Option<String>,
    attachments: Option<Vec<Attachment>>,
    model: Option<String>,
    effort: Option<String>,
    plan_mode: Option<bool>,
    permission_level: Option<String>,
}

impl Prompt {
    /// Composers fill in the app's defaults, so a value equal to a default is
    /// nobody's choice.
    fn choice(&self, db: &Database) -> Result<Choice, String> {
        let default = |key: &str| db.get_app_setting(key).map_err(text);
        let chosen = |value: &Option<String>, default: Option<String>| {
            let value = value.as_deref().map(str::trim)?;
            (!value.is_empty() && Some(value) != default.as_deref()).then(|| value.to_string())
        };
        Ok(Choice {
            model: chosen(&self.model, default("default_model")?),
            effort: chosen(&self.effort, default("default_effort")?).filter(|e| e != "auto"),
            plan_mode: self.plan_mode == Some(true)
                && default("default_plan_mode")?.as_deref() != Some("true"),
            level: self.permission_level.clone().filter(|l| l != "full"),
        })
    }
}

/// Put a client's prompt into the terminal of its session. Returns when
/// Claude has it, not when it has answered.
pub(crate) async fn send_prompt(
    state: &Arc<ServerState>,
    id: &str,
    params: Value,
    sender: Viewer,
) -> Result<(), String> {
    let prompt: Prompt = serde_json::from_value(params).map_err(text)?;
    let sessions = sessions(state);
    let files: Vec<FileAttachment> = prompt
        .attachments
        .iter()
        .flatten()
        .map(|file| FileAttachment {
            media_type: file.media_type.clone().unwrap_or_default(),
            data_base64: file.data_base64.clone(),
            text_content: None,
            filename: Some(file.filename.clone()),
        })
        .collect();
    {
        let db = open_db(state)?;
        let choice = prompt.choice(&db)?;
        let wanted = limits_of(&db, id, &choice)?;
        let runs = sessions
            .get(id)
            .is_some_and(|session| session.state != ActivityState::Exited);
        state.claude.launches().choose(id, choice, &wanted, runs)?;
    }
    let content = {
        let (id, content) = (id.to_string(), prompt.content.unwrap_or_default());
        tokio::task::spawn_blocking(move || native::attachments::with_files(&id, &content, &files))
            .await
            .map_err(text)
            .and_then(|content| content)
    };
    let sent = match content {
        Ok(content) => sessions.send_with_files(id, content, sender).await,
        Err(e) => Err(e),
    };
    state.claude.launches().chosen.remove(id);
    sent
}

struct Host {
    state: Weak<ServerState>,
}

#[async_trait::async_trait]
impl ClaudeHost for Host {
    /// Nobody sits at a server that runs alone.
    fn has_its_own_person(&self) -> bool {
        false
    }

    async fn prepare(
        &self,
        id: &str,
        initial_prompt: Option<&str>,
    ) -> Result<(String, NativeCommand), String> {
        let state = self.state.upgrade().ok_or("The server is stopping")?;
        let command = command(&state, id, initial_prompt).await;
        if command.is_err() {
            state.claude.launches().limits.remove(id);
        }
        command
    }

    fn changed(&self, session: &LiveSession) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        if session.state == ActivityState::Exited {
            let id = &session.chat_session_id;
            state.claude.launches().limits.remove(id);
        }
        state.emit(json!({ "event": "claude-session-changed", "payload": session }));
    }

    fn claude_session_id(&self, id: &str, claude_id: &str) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let save = || -> Result<(), String> {
            let db = open_db(&state)?;
            let session = db.get_chat_session(id).map_err(text)?;
            match session {
                Some(s) if s.session_id.as_deref() != Some(claude_id) => db
                    .save_chat_session_state(id, claude_id, s.turn_count)
                    .map_err(text),
                _ => Ok(()),
            }
        };
        if let Err(e) = save() {
            tracing::warn!(target: "owlroom::ws", chat_session_id = id, "could not save Claude's session id: {e}");
        }
    }

    fn not_started(&self, id: &str) {
        if let Some(state) = self.state.upgrade() {
            state.claude.launches().limits.remove(id);
        }
    }

    fn renamed(&self, id: &str, name: &str) {
        if let Some(state) = self.state.upgrade() {
            let payload = json!({ "session_id": id, "name": name });
            state.emit(json!({ "event": "session-renamed", "payload": payload }));
        }
    }

    fn opened_by(&self, id: &str, lead: &str) {
        if let Some(state) = self.state.upgrade() {
            state.claude.opened_by(id, lead);
        }
    }

    fn emit(&self, event: &str, payload: serde_json::Value) {
        if let Some(state) = self.state.upgrade() {
            state.emit(json!({ "event": event, "payload": payload }));
        }
    }

    fn activity(&self, entry: &Activity) {
        if let Some(state) = self.state.upgrade() {
            state.emit(json!({ "event": ACTIVITY_EVENT, "payload": entry.event() }));
        }
    }

    fn open_db(&self) -> Result<Database, String> {
        open_db(&*self.state.upgrade().ok_or("The server is stopping")?)
    }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn open_db(state: &ServerState) -> Result<Database, String> {
    Database::open(&state.db_path).map_err(text)
}

/// Everything the database says about one launch.
struct Plan {
    session: ChatSession,
    workspace: Workspace,
    repo: Option<Repository>,
    worktree: String,
    instructions: Option<String>,
    disabled_providers: std::collections::HashSet<String>,
    input_values: HashMap<String, String>,
    open_mode: OpenMode,
    level: Option<String>,
    /// Without the extra flags, which need the CLI.
    settings: AgentSettings,
}

impl Plan {
    fn read(state: &ServerState, id: &str) -> Result<Self, String> {
        let db = open_db(state)?;
        let session = db.get_chat_session(id).map_err(text)?.ok_or(NOT_FOUND)?;
        if runs_other_harness(&db, &session)? {
            return Err(NOT_CLAUDE.into());
        }
        if session.status == SessionStatus::Archived {
            return Err("This session is archived. Restore it first.".into());
        }
        let workspace = db
            .list_workspaces()
            .map_err(text)?
            .into_iter()
            .find(|w| w.id == session.workspace_id)
            .ok_or("Workspace not found")?;
        let worktree = workspace
            .worktree_path
            .clone()
            .ok_or("Workspace has no worktree")?;
        let repo = db.get_repository(&workspace.repository_id).map_err(text)?;
        let choice = state.claude.launches().begin(id, &db)?;
        let level = limits_of(&db, id, &choice)?.level;
        let mut backend_runtime = AgentBackendRuntime::default();
        owlroom::claude_accounts::apply_workspace_account(
            &db,
            &workspace.id,
            &mut backend_runtime,
        )?;
        let mcp_rows = db
            .list_repository_mcp_servers(&workspace.repository_id)
            .map_err(text)?;
        let settings = AgentSettings {
            model: choice.model,
            effort: choice.effort,
            plan_mode: choice.plan_mode,
            mcp_config: owlroom::mcp::cli_config_from_rows(&mcp_rows),
            backend_runtime,
            review_session: level.as_deref() == Some("review"),
            additional_dirs: owlroom::session_dirs::list_session_dirs(&db, id).unwrap_or_default(),
            session_rules: owlroom::pr_review::rules::session_rules(&db, id).map_err(text)?,
            ..Default::default()
        };
        let open_mode = db.get_app_setting(OPEN_MODE_SETTING).map_err(text)?;
        Ok(Self {
            instructions: repo.as_ref().and_then(instructions),
            disabled_providers: owlroom::env_provider::load_disabled_providers(
                &db,
                repo.as_ref().map_or("", |r| r.id.as_str()),
            ),
            input_values: db
                .get_workspace_input_values(&workspace.id)
                .map_err(text)?
                .unwrap_or_default()
                .into_iter()
                .collect(),
            open_mode: OpenMode::from_setting(open_mode.as_deref()),
            session,
            workspace,
            repo,
            worktree,
            level,
            settings,
        })
    }
}

fn instructions(repo: &Repository) -> Option<String> {
    owlroom::config::load_config(std::path::Path::new(&repo.path))
        .ok()
        .flatten()
        .and_then(|config| config.instructions)
        .or_else(|| repo.custom_instructions.clone())
}

/// Whether the session is known to run on something other than Claude Code.
/// This server only runs Claude, so the app's default backend says nothing
/// about a session that never ran.
fn runs_other_harness(db: &Database, session: &ChatSession) -> Result<bool, String> {
    let setting = |key: &str| db.get_app_setting(key).map_err(text);
    let picked = setting(&format!("model_provider:{}", session.id))?;
    let Some(picked) = picked
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
    else {
        return Ok(session.cli_invocation.as_deref().is_some_and(ran_other));
    };
    let saved = setting("agent_backends_config")?
        .and_then(|raw| serde_json::from_str::<Vec<Value>>(&raw).ok())
        .unwrap_or_default()
        .into_iter()
        // Entries of a newer version are skipped.
        .filter_map(|entry| serde_json::from_value::<AgentBackendConfig>(entry).ok());
    let known = [
        AgentBackendConfig::builtin_codex_native(),
        AgentBackendConfig::builtin_codex_subscription(),
        AgentBackendConfig::builtin_antigravity(),
    ];
    Ok(saved
        .chain(known)
        .find(|backend| backend.id == picked)
        .is_some_and(|b| b.effective_harness() != AgentBackendRuntimeHarness::ClaudeCode))
}

/// Whether a recorded command line starts another agent.
fn ran_other(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default();
    let first = first.trim_matches(['\'', '"']);
    let program = first.rsplit(['/', '\\']).next().unwrap_or_default();
    ["codex", "agy", "antigravity"]
        .iter()
        .any(|other| program.starts_with(other))
}

async fn command(
    state: &Arc<ServerState>,
    id: &str,
    prompt: Option<&str>,
) -> Result<(String, NativeCommand), String> {
    let mut plan = Plan::read(state, id)?;
    plan.settings.extra_claude_flags =
        handler::extra_claude_flags(state, &plan.workspace.repository_id).await;

    let mut resolved_env = handler::resolve_workspace_env(
        state,
        &plan.workspace,
        plan.repo.as_ref(),
        &plan.worktree,
        plan.disabled_providers,
    )
    .await;
    for (key, value) in plan.input_values {
        resolved_env.vars.insert(key, Some(value));
    }
    let working_dir = PathBuf::from(&plan.worktree);
    let start = native::fork::start_for(
        &open_db(state)?,
        id,
        &working_dir,
        plan.session.session_id.as_deref(),
        &plan.settings.backend_runtime,
        Some(&resolved_env),
    )?;
    let ws_env = workspace_env(&plan.workspace, plan.repo.as_ref()).await;
    let claude_id = start.saved_id().to_string();
    let opens_sessions = native::may_open_sessions(&plan.session, plan.level.as_deref());
    let command = native::build_native_claude(NativeClaudeParams {
        working_dir,
        session: start,
        permission: plan
            .level
            .as_deref()
            .map(owlroom::permissions::tools_for_level),
        open_mode: plan.open_mode,
        custom_instructions: plan.instructions,
        settings: plan.settings,
        ws_env: Some(ws_env),
        resolved_env: Some(resolved_env),
        // No local IPC here to register child runs against.
        agent_identity: None,
        name: plan.session.claude_name,
        opens_sessions,
        initial_prompt: prompt.map(str::to_string),
    })
    .await?;
    // Before the process starts: a crash must not lose the conversation.
    let db = open_db(state)?;
    db.save_chat_session_state(id, &claude_id, plan.session.turn_count)
        .map_err(text)?;
    db.set_chat_session_cli_invocation(id, "claude")
        .map_err(text)?;
    Ok((plan.workspace.id, command))
}

async fn workspace_env(workspace: &Workspace, repo: Option<&Repository>) -> WorkspaceEnv {
    let repo_path = repo.map_or("", |r| r.path.as_str());
    let default_branch = match repo.and_then(|r| r.base_branch.clone()) {
        Some(branch) => branch,
        None => {
            let remote = repo.and_then(|r| r.default_remote.as_deref());
            owlroom::git::default_branch(repo_path, remote)
                .await
                .unwrap_or_else(|_| "main".into())
        }
    };
    WorkspaceEnv::from_workspace(workspace, repo_path, default_branch)
}

#[cfg(test)]
#[path = "claude_host_tests.rs"]
mod tests;
