//! What the desktop provides for native Claude sessions: how to start
//! `claude` for a chat session ([`prepare`](ClaudeHost::prepare)) and what
//! happens when a session changes. The sessions themselves live in
//! `owlroom::claude_sessions`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use owlroom::agent::AgentSettings;
use owlroom::claude_sessions::activity::{ACTIVITY_EVENT, Activity};
use owlroom::claude_sessions::agents::{Seat, SessionAgent, launch};
use owlroom::claude_sessions::launch::{self as claude_launch, About, OPEN_MODE_SETTING, OpenMode};
use owlroom::claude_sessions::{
    self, ActivityState, ClaudeHost, LiveSession, NOT_CLAUDE, NOT_FOUND, NativeClaudeParams,
    NativeCommand, SessionStart,
};
use owlroom::claude_sign_in::{SIGNED_OUT, SignIn};
use owlroom::db::Database;
use owlroom::env::WorkspaceEnv;
use owlroom::env_provider::ResolvedEnv;
use owlroom::factory::orchestration::SessionFactoryInfo;
use owlroom::model::{Repository, SessionStatus, Workspace};

use crate::claude_attention::Attention;
use crate::commands::agent_backends;
use crate::commands::claude_session::{local_viewer, machine_name};
use crate::session_agents;
use crate::state::{AppState, ClaudeFlagDiscovery};

/// Payload: [`LiveSession`], or `{chat_session_id, workspace_id, shared}` for
/// a session that is not running.
pub(crate) const CLAUDE_SESSION_CHANGED: &str = "claude-session-changed";

/// What the caller of one launch chose on purpose. `None` fields leave the
/// decision to the person's own CLI settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LaunchChoice {
    /// The backend the send resolved to, and the model for one that is not
    /// Claude's own.
    pub backend_id: Option<String>,
    pub backend_model: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub plan_mode: bool,
    pub disable_1m_context: bool,
    pub permission_level: Option<String>,
}

/// What a process may not do, because its launch asked for less than the
/// person's own setup allows.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Limits {
    pub level: Option<String>,
    pub plan_mode: bool,
}

impl Limits {
    pub(crate) fn of(factory: &SessionFactoryInfo, choice: &LaunchChoice) -> Self {
        let requested = choice.permission_level.as_deref();
        Self {
            level: factory
                .level_cap(requested)
                .or(requested)
                .map(str::to_string),
            plan_mode: choice.plan_mode,
        }
    }

    /// Whether a process started with `self` is as restricted as `wanted`.
    fn covers(&self, wanted: &Self) -> bool {
        (wanted.level.is_none() || wanted.level == self.level)
            && (!wanted.plan_mode || self.plan_mode)
    }
}

/// A launch that began this long ago has failed.
const LAUNCH_TIME: Duration = Duration::from_secs(120);

/// What sends and launches tell each other about a session.
#[derive(Default)]
pub(crate) struct Launches(Mutex<Notes>);

#[derive(Default)]
struct Notes {
    chosen: HashMap<String, LaunchChoice>,
    /// Limits of the last launch, and when it began.
    limits: HashMap<String, (Limits, Instant)>,
    /// Sessions whose current turn must not announce that it finished.
    quiet: HashSet<String>,
    /// Sessions whose next launch shows Claude's own sign-in if it has to.
    in_terminal: HashSet<String>,
}

impl Launches {
    fn notes(&self) -> MutexGuard<'_, Notes> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Leave `choice` for the launch a send is about to cause, until
    /// [`Self::withdraw`]. Fails when a process that runs, or is starting
    /// right now, may do more than `wanted`: the prompt must not reach it.
    pub(crate) fn choose(
        &self,
        chat_session_id: &str,
        choice: LaunchChoice,
        wanted: &Limits,
        runs: bool,
    ) -> Result<(), String> {
        let mut notes = self.notes();
        let current = match notes.limits.get(chat_session_id) {
            Some((limits, began)) if runs || began.elapsed() < LAUNCH_TIME => Some(limits.clone()),
            _ => runs.then(Limits::default),
        };
        if current.is_some_and(|limits| !limits.covers(wanted)) {
            return Err(MORE_ALLOWED.into());
        }
        if !runs {
            notes.chosen.insert(chat_session_id.into(), choice);
        }
        Ok(())
    }

    /// What `lead` opens may do no more than `lead` itself.
    fn opened_by(&self, chat_session_id: &str, lead: &str) {
        let mut notes = self.notes();
        let limits = notes.limits.get(lead).map(|(limits, _)| limits.clone());
        if let Some(limits) = limits.filter(|limits| *limits != Limits::default()) {
            let choice = LaunchChoice {
                permission_level: limits.level,
                plan_mode: limits.plan_mode,
                ..LaunchChoice::default()
            };
            notes.chosen.insert(chat_session_id.into(), choice);
        }
    }

    pub(crate) fn withdraw(&self, chat_session_id: &str) {
        self.notes().chosen.remove(chat_session_id);
    }

    /// A launch begins. In one step with [`Self::choose`]: a send either
    /// leaves its choice in time or sees what the launch may do.
    fn begin(&self, chat_session_id: &str, factory: &SessionFactoryInfo) -> Option<LaunchChoice> {
        let mut notes = self.notes();
        let choice = notes.chosen.remove(chat_session_id);
        let limits = Limits::of(factory, &choice.clone().unwrap_or_default());
        notes
            .limits
            .insert(chat_session_id.into(), (limits, Instant::now()));
        choice
    }

    /// The person signs in in Claude's terminal. Counts for one launch.
    pub(crate) fn use_terminal(&self, chat_session_id: &str) {
        self.notes().in_terminal.insert(chat_session_id.into());
    }

    fn takes_terminal(&self, chat_session_id: &str) -> bool {
        self.notes().in_terminal.remove(chat_session_id)
    }

    /// The process is gone, or never started.
    fn over(&self, chat_session_id: &str) {
        self.notes().limits.remove(chat_session_id);
    }

    pub(crate) fn set_quiet(&self, chat_session_id: &str, quiet: bool) {
        let mut notes = self.notes();
        if quiet {
            notes.quiet.insert(chat_session_id.into());
        } else {
            notes.quiet.remove(chat_session_id);
        }
    }

    pub(crate) fn is_quiet(&self, chat_session_id: &str) -> bool {
        self.notes().quiet.contains(chat_session_id)
    }
}

/// A prompt that asks for less than the running process may do.
pub(crate) const MORE_ALLOWED: &str = "Claude already runs in this session with more permissions than this prompt asks for. \
     Stop the session first, then send it again.";

/// Everything the database says about one launch.
pub(crate) struct Plan {
    workspace: Workspace,
    repo: Option<Repository>,
    worktree: PathBuf,
    /// Claude's id of the conversation so far.
    saved: Option<String>,
    turn_count: u32,
    factory: SessionFactoryInfo,
    backend_id: Option<String>,
    /// The backend's model. Only passed on for a backend other than Claude's
    /// own; see `settings.model` for an explicit choice.
    backend_model: Option<String>,
    /// The permission level this launch is limited to.
    pub(crate) level: Option<String>,
    /// Without backend and extra flags, which need the app state.
    pub(crate) settings: AgentSettings,
    pub(crate) open_mode: OpenMode,
    instructions: Option<String>,
    /// What other sessions call this one.
    name: Option<String>,
    opens_sessions: bool,
    is_lead: bool,
}

impl Plan {
    /// Read the plan for `id`. Without a `choice` nothing but what was set on
    /// purpose for this session or repository goes in: the app's defaults and
    /// the old chat's `permission_level:<session>` are not looked at.
    pub(crate) fn read(
        db: &Database,
        id: &str,
        factory: SessionFactoryInfo,
        choice: Option<LaunchChoice>,
    ) -> Result<Self, String> {
        let text = |e: &dyn std::fmt::Display| e.to_string();
        let session = db
            .get_chat_session(id)
            .map_err(|e| text(&e))?
            .ok_or(NOT_FOUND)?;
        if choice.is_none() && agent_backends::session_runs_other_harness(db, id) {
            return Err(NOT_CLAUDE.into());
        }
        if session.status == SessionStatus::Archived {
            return Err("This session is archived. Restore it first.".into());
        }
        let workspace = db
            .list_workspaces()
            .map_err(|e| text(&e))?
            .into_iter()
            .find(|w| w.id == session.workspace_id)
            .ok_or("Workspace not found")?;
        let worktree = workspace
            .worktree_path
            .as_ref()
            .map(PathBuf::from)
            .ok_or("Workspace has no worktree")?;
        let repo = db
            .get_repository(&workspace.repository_id)
            .map_err(|e| text(&e))?;
        let own_backend = |key: &str| {
            db.get_app_setting(&format!("{key}:{id}"))
                .map(|value| value.filter(|v| !v.trim().is_empty()))
                .map_err(|e| e.to_string())
        };
        let (backend_id, backend_model) = match &choice {
            Some(choice) => (choice.backend_id.clone(), choice.backend_model.clone()),
            None => (own_backend("model_provider")?, None),
        };
        let backend_model = match (&backend_id, backend_model) {
            (Some(_), None) => own_backend("model")?,
            (_, model) => model,
        };
        let (backend_id, backend_model) = agent_backends::resolve_backend_request_defaults(
            db,
            backend_id.as_deref(),
            backend_model.as_deref(),
        )?;

        let choice = choice.unwrap_or_default();
        let level = Limits::of(&factory, &choice).level;
        if let Some(level) = level.as_deref()
            && !owlroom::permissions::is_known_level(level)
        {
            tracing::warn!(target: "owlroom::chat", level, "unknown permission level — falling back to readonly");
        }
        let opens_sessions =
            owlroom::claude_sessions::may_open_sessions(&session, level.as_deref());
        let mcp_rows = db
            .list_repository_mcp_servers(&workspace.repository_id)
            .map_err(|e| text(&e))?;
        let settings = AgentSettings {
            model: choice.model,
            effort: choice.effort,
            plan_mode: choice.plan_mode,
            disable_1m_context: choice.disable_1m_context,
            mcp_config: owlroom::mcp::cli_config_from_rows(&mcp_rows),
            review_session: level.as_deref() == Some("review"),
            additional_dirs: owlroom::session_dirs::list_session_dirs(db, id).unwrap_or_default(),
            session_rules: owlroom::pr_review::rules::session_rules(db, id)
                .map_err(|e| text(&e))?,
            ..Default::default()
        };
        let open_mode = OpenMode::from_setting(
            db.get_app_setting(OPEN_MODE_SETTING)
                .map_err(|e| text(&e))?
                .as_deref(),
        );
        let instructions = repo.as_ref().and_then(|repo| {
            owlroom::config::load_config(Path::new(&repo.path))
                .ok()
                .flatten()
                .and_then(|config| config.instructions)
                .or_else(|| repo.custom_instructions.clone())
        });
        Ok(Self {
            worktree,
            repo,
            saved: session.session_id.filter(|id| !id.trim().is_empty()),
            turn_count: session.turn_count,
            name: session.claude_name,
            opens_sessions,
            is_lead: session.is_lead,
            factory,
            backend_id,
            backend_model,
            level,
            settings,
            open_mode,
            instructions,
            workspace,
        })
    }

    /// What to start, still without the workspace's environment.
    fn params(self, session: SessionStart) -> NativeClaudeParams {
        NativeClaudeParams {
            permission: self.permission(),
            working_dir: self.worktree,
            session,
            open_mode: self.open_mode,
            custom_instructions: self.instructions,
            settings: self.settings,
            ws_env: None,
            resolved_env: None,
            agent_identity: None,
            name: self.name,
            opens_sessions: self.opens_sessions,
            is_lead: self.is_lead,
            initial_prompt: None,
            sign_in: SignIn::default(),
        }
    }

    fn permission(&self) -> Option<Vec<String>> {
        self.level
            .as_deref()
            .map(owlroom::permissions::tools_for_level)
    }
}

/// The desktop's [`ClaudeHost`].
pub struct DesktopClaudeHost {
    app: AppHandle,
    attention: Attention,
}

impl DesktopClaudeHost {
    /// Connect the app's Claude sessions to this window. Called once, when
    /// the app starts.
    pub fn attach(app: &AppHandle) {
        let sessions = app.state::<AppState>().claude_sessions.clone();
        sessions.set_host(Arc::new(Self {
            app: app.clone(),
            attention: Attention::new(app.clone()),
        }));
        sessions.set_me(&local_viewer(&app.state::<AppState>()));
    }

    async fn command(
        &self,
        id: &str,
        prompt: Option<&str>,
    ) -> Result<(String, NativeCommand), String> {
        let app = &self.app;
        let state = app.state::<AppState>();
        // First: it counts for this launch, also when that comes to nothing.
        let in_terminal = state.claude_launches.takes_terminal(id);
        let plan = plan_of(&open_db(&state)?, id, Some(&state.claude_launches))?;
        let sign_in = SignIn {
            in_terminal,
            ..SignIn::here(!in_terminal)
        };
        let workspace_id = plan.workspace.id.clone();
        if plan.workspace.sleeping {
            crate::commands::workspace_sleep::wake_workspace_inner(&workspace_id, app, &state)
                .await?;
        }
        // What an earlier agent of this session left for the next one.
        let agents = state.agents.read().await;
        let prelude = agents
            .get(id)
            .and_then(|agent| agent.pending_history_prelude.clone());
        drop(agents);
        let hands_over = prompt.is_some() && prelude.is_some();
        let initial_prompt = prompt.map(|prompt| match prelude {
            Some(prelude) => {
                owlroom::agent::history_seeder::merge_prelude_with_user_message(&prelude, prompt)
            }
            None => prompt.to_string(),
        });

        let turn_count = plan.turn_count;
        let built = build(app, id, plan, initial_prompt, sign_in).await;
        if let Err(why) = &built {
            keep_as_claude(&open_db(&state)?, id, why)?;
        }
        let command = built?.begin(&state, id, turn_count).await?;
        if hands_over && let Some(agent) = state.agents.write().await.get_mut(id) {
            agent.pending_history_prelude = None;
        }
        Ok((workspace_id, command))
    }
}

/// Whether this session would open now, as far as the sign-in goes. One that
/// runs has to take messages again, too, see `ClaudeSessions::signs_in_with`.
/// `None` while the workspace sleeps: a question does not wake it, starts
/// nothing and leaves no trace.
pub(crate) async fn is_signed_in(app: &AppHandle, id: &str) -> Result<Option<bool>, String> {
    let sessions = app.state::<AppState>().claude_sessions.clone();
    let Some(sign_in) = sessions.signs_in_with(id, SignIn::here(true)) else {
        return Ok(Some(false));
    };
    let db = open_db(&app.state::<AppState>())?;
    let plan = plan_of(&db, id, None)?;
    if plan.workspace.sleeping {
        return Ok(None);
    }
    // The others have a sign-in of their own.
    if !SessionAgent::of(&db, id)?.is_claude() {
        return Ok(Some(true));
    }
    drop(db);
    // Another trouble shows when the session opens.
    let built = build(app, id, plan, None, sign_in).await;
    Ok(Some(!built.is_err_and(|e| e == SIGNED_OUT)))
}

/// The plan for a launch. Without `launches` only for a question: what a send
/// or the person left for the next launch stays there.
fn plan_of(db: &Database, id: &str, launches: Option<&Launches>) -> Result<Plan, String> {
    let factory = crate::commands::factory::orchestrator::factory_session(db, id)?;
    let choice = launches.and_then(|launches| launches.begin(id, &factory));
    Plan::read(db, id, factory, choice)
}

/// Whoever signs in after this wants Claude, also where the default is another
/// agent.
fn keep_as_claude(db: &Database, id: &str, why: &str) -> Result<(), String> {
    if why != SIGNED_OUT {
        return Ok(());
    }
    let marked = db.set_chat_session_cli_invocation(id, "claude");
    marked.map_err(|e| e.to_string())
}

/// Why no other agent can hold this session, if so.
pub(crate) fn why_only_claude(
    state: &AppState,
    db: &Database,
    id: &str,
) -> Result<Option<&'static str>, String> {
    let plan = plan_of(db, id, None)?;
    let trust = owlroom::code_trust::for_workspace_at(&state.db_path, &plan.workspace.id);
    let start = SessionStart::default();
    Ok(launch::why_not(&plan.params(start), trust.is_trusted()))
}

/// The command of a session and the conversation it opens.
pub(crate) struct Opening {
    pub start: SessionStart,
    pub command: NativeCommand,
    pub worktree: PathBuf,
    pub config_dir: Option<PathBuf>,
    /// Set when another agent than Claude holds the session.
    pub seat: Option<Seat>,
}

/// All that a program needs which runs for this session.
struct Prepared {
    agent: SessionAgent,
    start: SessionStart,
    params: NativeClaudeParams,
    env: ResolvedEnv,
    config_dir: Option<PathBuf>,
}

async fn prepare(
    app: &AppHandle,
    id: &str,
    mut plan: Plan,
    initial_prompt: Option<String>,
    sign_in: SignIn,
) -> Result<Prepared, String> {
    let state = app.state::<AppState>();
    owlroom::missing_cli::precheck_cwd(&plan.worktree)?;

    let mut runtime = agent_backends::resolve_backend_runtime(
        &state,
        plan.backend_id.as_deref(),
        plan.backend_model.as_deref(),
    )
    .await?;
    if runtime.harness != owlroom::agent_backend::AgentBackendRuntimeHarness::ClaudeCode {
        return Err(NOT_CLAUDE.into());
    }
    if !runtime.env.is_empty() {
        // Another provider's model has no other way to be named.
        plan.settings.model = plan.settings.model.or(plan.backend_model.take());
    }
    {
        let db = open_db(&state)?;
        owlroom::claude_accounts::apply_workspace_account(&db, &plan.workspace.id, &mut runtime)?;
    }
    plan.settings.extra_claude_flags = extra_flags(&state, &plan.workspace.repository_id).await;
    plan.settings.backend_runtime = runtime;

    let env = resolve_env(app, &state, &plan).await?;
    let agent = SessionAgent::of(&open_db(&state)?, id)?;
    if agent.is_claude() && !claude_is_installed(&plan.worktree, &env).await {
        return Err(owlroom::missing_cli::format_err("claude"));
    }
    let start = claude_sessions::fork::start_for(
        &open_db(&state)?,
        id,
        &plan.worktree,
        plan.saved.as_deref(),
        &plan.settings.backend_runtime,
        Some(&env),
    )?;
    let ws_env = workspace_env(&plan, id).await;
    let config_dir = claude_sessions::claude_config_dir(&plan.settings.backend_runtime, Some(&env));
    let params = NativeClaudeParams {
        ws_env: Some(ws_env),
        resolved_env: None,
        agent_identity: Some(state.child_auth.identity_for(id)),
        initial_prompt,
        sign_in,
        ..plan.params(start.clone())
    };
    Ok(Prepared {
        agent,
        start,
        params,
        env,
        config_dir,
    })
}

/// The command of a session and the conversation it opens. Changes nothing.
async fn build(
    app: &AppHandle,
    id: &str,
    plan: Plan,
    initial_prompt: Option<String>,
    sign_in: SignIn,
) -> Result<Opening, String> {
    let worktree = plan.worktree.clone();
    let Prepared {
        agent,
        start,
        params,
        env,
        config_dir,
    } = prepare(app, id, plan, initial_prompt, sign_in).await?;
    let (command, seat) = if agent.is_claude() {
        let resolved_env = Some(env);
        let params = NativeClaudeParams {
            resolved_env,
            ..params
        };
        (claude_sessions::build_native_claude(params).await?, None)
    } else {
        let state = app.state::<AppState>();
        let seat = session_agents::seat(&state, id, agent, &start, &worktree, config_dir.clone())?;
        let built = launch::build(agent, params, &env, &seat).await?;
        (built, Some(seat))
    };
    Ok(Opening {
        start,
        command,
        worktree,
        config_dir,
        seat,
    })
}

/// The program of a session of this machine, to be asked about itself, and
/// which one it is. It has the folder, the environment and the limits of the
/// session.
pub(crate) async fn question(
    app: &AppHandle,
    id: &str,
    about: About,
) -> Result<(SessionAgent, NativeCommand), String> {
    let plan = {
        let state = app.state::<AppState>();
        // Asked like that, Claude doesn't ask back whether the folder is
        // trusted. So not before somebody has said so to the session itself.
        let live = state.claude_sessions.get(id);
        let has_begun = live.is_some_and(|live| !live.waiting.is_some_and(|w| w.at_start));
        if !has_begun {
            return Err("the session has not started yet".into());
        }
        plan_of(&open_db(&state)?, id, None)?
    };
    if plan.workspace.sleeping {
        return Err("the workspace sleeps".into());
    }
    let Prepared {
        agent, params, env, ..
    } = prepare(app, id, plan, None, SignIn::here(false)).await?;
    let command = if agent.is_claude() {
        let resolved_env = Some(env);
        let params = NativeClaudeParams {
            resolved_env,
            ..params
        };
        claude_launch::question(params, about).await?
    } else {
        launch::question(agent, params, &env).await?
    };
    Ok((agent, command))
}

fn open_db(state: &AppState) -> Result<Database, String> {
    Database::open(&state.db_path).map_err(|e| e.to_string())
}

/// The extra CLI flags from Settings.
async fn extra_flags(state: &AppState, repo_id: &str) -> Vec<(String, Option<String>)> {
    let flags = state.claude_flag_defs.read().await;
    let ClaudeFlagDiscovery::Ok(defs) = &*flags else {
        return Vec::new();
    };
    let resolved = open_db(state).and_then(|db| {
        owlroom::claude_flags_store::resolve_for_repo(&db, defs, Some(repo_id))
            .map_err(|e| e.to_string())
    });
    resolved.unwrap_or_else(|e| {
        tracing::warn!(target: "owlroom::chat", repo_id, error = %e, "failed to resolve claude flags");
        Vec::new()
    })
}

/// The workspace's environment: shell, env providers, input values.
async fn resolve_env(
    app: &AppHandle,
    state: &AppState,
    plan: &Plan,
) -> Result<ResolvedEnv, String> {
    use crate::commands::env;
    let ws = &plan.workspace;
    let info = owlroom::plugin_runtime::host_api::WorkspaceInfo {
        id: ws.id.clone(),
        name: ws.name.clone(),
        branch: owlroom::workspace_sync::branch_of(ws),
        worktree_path: plan.worktree.to_string_lossy().into_owned(),
        repo_path: plan.repo.as_ref().map_or(String::new(), |r| r.path.clone()),
        repo_id: plan.repo.as_ref().map(|r| r.id.clone()),
        code_trust: Some(owlroom::code_trust::for_workspace_at(
            &state.db_path,
            &ws.id,
        )),
    };
    let disabled = {
        let repo_id = info.repo_id.as_deref().unwrap_or_default();
        env::load_disabled_providers(&open_db(state)?, repo_id)
    };
    let registry = state.plugins_snapshot().await;
    let (progress, output) = env::make_env_sinks(app.clone(), ws.id.clone());
    let mut resolved = owlroom::env_provider::resolve_with_registry_streaming(
        &registry,
        &state.env_cache,
        &plan.worktree,
        &info,
        &disabled,
        Some(&progress),
        Some(output),
    )
    .await;
    if plan.factory.project_review.is_some() {
        resolved.keep_users_gh_target();
    }
    env::merge_workspace_input_env(&open_db(state)?, &ws.id, &mut resolved);
    env::register_resolved_with_watcher(state, &plan.worktree, &resolved.sources).await;
    Ok(resolved)
}

async fn workspace_env(plan: &Plan, id: &str) -> WorkspaceEnv {
    let repo_path = plan.repo.as_ref().map_or("", |r| r.path.as_str());
    let default_branch = match plan.repo.as_ref().and_then(|r| r.base_branch.clone()) {
        Some(branch) => branch,
        None => {
            let remote = plan.repo.as_ref().and_then(|r| r.default_remote.as_deref());
            owlroom::git::default_branch(repo_path, remote)
                .await
                .unwrap_or_else(|_| "main".into())
        }
    };
    let mut env = WorkspaceEnv::from_workspace(&plan.workspace, repo_path, default_branch);
    env.session_vars = crate::commands::factory::orchestrator::session_env_vars(&plan.factory, id);
    env
}

/// Whether there is a `claude` to start. Asked before the terminal opens, so
/// the user gets the install options instead of an empty terminal.
async fn claude_is_installed(worktree: &Path, env: &ResolvedEnv) -> bool {
    let claude = owlroom::agent::resolve_claude_path().await;
    let path = Path::new(&claude);
    if path.is_absolute() {
        return path.is_file();
    }
    // A nix shell brings its own programs; only it can tell.
    if owlroom::env_provider::nix_develop_command_wrap(worktree, env, &claude, &[]).is_some() {
        return true;
    }
    let workspace_path = env.vars.get("PATH").cloned().flatten();
    owlroom::env::which_in_enriched_path("claude").is_ok()
        || workspace_path.is_some_and(|dirs| on_path(&dirs))
}

fn on_path(dirs: &str) -> bool {
    let names: &[&str] = if cfg!(windows) {
        &["claude.exe", "claude.cmd"]
    } else {
        &["claude"]
    };
    std::env::split_paths(dirs).any(|dir| names.iter().any(|name| dir.join(name).is_file()))
}

#[async_trait::async_trait]
impl ClaudeHost for DesktopClaudeHost {
    async fn prepare(
        &self,
        chat_session_id: &str,
        initial_prompt: Option<&str>,
    ) -> Result<(String, NativeCommand), String> {
        let command = self.command(chat_session_id, initial_prompt).await;
        if command.is_err() {
            self.app
                .state::<AppState>()
                .claude_launches
                .over(chat_session_id);
        }
        command
    }

    fn changed(&self, session: &LiveSession) {
        if session.state == ActivityState::Exited {
            let state = self.app.state::<AppState>();
            state.claude_launches.over(&session.chat_session_id);
        }
        let _ = self.app.emit(CLAUDE_SESSION_CHANGED, session);
        self.attention.changed(session);
    }

    fn claude_session_id(&self, chat_session_id: &str, claude_session_id: &str) {
        let state = self.app.state::<AppState>();
        let saved =
            open_db(&state).and_then(|db| save_claude_id(&db, chat_session_id, claude_session_id));
        if let Err(e) = saved {
            tracing::warn!(target: "owlroom::chat", chat_session_id, error = %e, "could not save Claude's session id");
        }
    }

    fn not_started(&self, chat_session_id: &str) {
        let state = self.app.state::<AppState>();
        state.claude_launches.over(chat_session_id);
    }

    fn renamed(&self, chat_session_id: &str, name: &str) {
        let payload = serde_json::json!({ "session_id": chat_session_id, "name": name });
        let _ = self.app.emit("session-renamed", payload);
    }

    fn opened_by(&self, chat_session_id: &str, lead: &str) {
        let state = self.app.state::<AppState>();
        state.claude_launches.opened_by(chat_session_id, lead);
        let copied = open_db(&state).and_then(|db| {
            for key in ["model_provider", "model"] {
                let of = |id: &str| format!("{key}:{id}");
                let chosen = db.get_app_setting(&of(lead)).map_err(|e| e.to_string())?;
                if let Some(chosen) = chosen {
                    db.set_app_setting(&of(chat_session_id), &chosen)
                        .map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        });
        if let Err(e) = copied {
            tracing::warn!(target: "owlroom::chat", "a new session keeps the default model: {e}");
        }
    }

    fn emit(&self, event: &str, payload: serde_json::Value) {
        crate::tag_notice::follow(&self.app, event, &payload);
        let _ = self.app.emit(event, payload);
    }

    fn activity(&self, entry: &Activity) {
        let _ = self.app.emit(ACTIVITY_EVENT, entry.host_event());
    }

    fn own_names(&self) -> Vec<String> {
        let me = local_viewer(&self.app.state::<AppState>());
        vec![me.name, machine_name()]
    }

    fn open_db(&self) -> Result<Database, String> {
        open_db(&self.app.state::<AppState>())
    }
}

fn save_claude_id(db: &Database, id: &str, claude_id: &str) -> Result<(), String> {
    let session = db.get_chat_session(id).map_err(|e| e.to_string())?;
    match session {
        Some(session) if session.session_id.as_deref() != Some(claude_id) => db
            .save_chat_session_state(id, claude_id, session.turn_count)
            .map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "claude_host_tests.rs"]
mod tests;
