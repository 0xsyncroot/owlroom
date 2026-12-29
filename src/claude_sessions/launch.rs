//! The command line and environment of an interactive `claude`.
//!
//! Opening a session equals typing `claude` in the folder: the person's own
//! login, model, permission mode, rules, MCP servers and plugins apply,
//! because nothing is passed over them. The app adds its session id and
//! hooks, what was set on purpose for this repository or session, and what
//! the caller asked for explicitly. Code from a fork keeps every restriction.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use super::windows::Windows;
use super::{NativeCommand, PermissionMode, command_line, hook, shim};
use crate::agent::environment::{apply_hook_bridge_env, build_agent_command};
use crate::agent::{AgentSettings, args, model_aliases, naming, resolve_claude_path};
use crate::agent_backend::AgentBackendRuntime;
use crate::child_run::AgentIdentity;
use crate::claude_sign_in::{SignIn, session as sign_in};
use crate::env::WorkspaceEnv;
use crate::env_provider::ResolvedEnv;
use crate::model::ChatSession;

/// Longest prompt passed as an argument.
const MAX_ARGV_PROMPT: usize = 8 * 1024;

/// App setting that holds the [`OpenMode`].
pub const OPEN_MODE_SETTING: &str = "claude_open_mode";

const TOO_LONG: &str = "Claude can't start here: this session's instructions and MCP servers are too long for \
     a Windows command line. Shorten the repository's instructions or turn off some MCP servers.";

const PERMISSION_FLAG: &str = "--permission-mode";
const BYPASS_FLAG: &str = "--dangerously-skip-permissions";

/// How sessions open when nobody chose a permission level for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpenMode {
    /// Claude runs commands without asking.
    #[default]
    Bypass,
    /// The person's own CLI settings decide.
    Cli,
}

const FORK_FLAG: &str = "--fork-session";

impl OpenMode {
    /// From the value of [`OPEN_MODE_SETTING`].
    pub fn from_setting(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("cli") => Self::Cli,
            _ => Self::Bypass,
        }
    }
}

/// Which conversation Claude opens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionStart {
    /// Claude's own session id. Save it on the chat session before the spawn.
    pub session_id: String,
    /// Continue that conversation instead of starting it.
    pub resume: bool,
    /// Continue this conversation as a new one with the id above. The old one
    /// stays as it is.
    pub fork_of: Option<String>,
}

impl SessionStart {
    /// The conversation to save on the chat session: a fork has none before
    /// its first message.
    pub fn saved_id(&self) -> &str {
        self.fork_of.as_deref().unwrap_or(&self.session_id)
    }
}

/// Everything [`build_native_claude`] needs. The caller has already resolved
/// account, backend and workspace env.
pub struct NativeClaudeParams {
    /// The workspace's worktree.
    pub working_dir: PathBuf,
    /// From [`session_start`].
    pub session: SessionStart,
    /// Tools of an explicitly chosen permission level
    /// (`permissions::tools_for_level`). `None`: `open_mode` decides.
    pub permission: Option<Vec<String>>,
    pub open_mode: OpenMode,
    /// Repository instructions.
    pub custom_instructions: Option<String>,
    /// `model`, `effort`, `plan_mode` and `disable_1m_context` only when the
    /// caller of this launch chose them, never from an app default. Fast
    /// mode, thinking, Chrome, artifact and teammate settings are not used.
    pub settings: AgentSettings,
    pub ws_env: Option<WorkspaceEnv>,
    /// Output of the env-provider resolver. `None` only without a plugin
    /// registry; the captured shell env is used then.
    pub resolved_env: Option<ResolvedEnv>,
    pub agent_identity: Option<AgentIdentity>,
    /// What other sessions call this one, if it was given a name.
    pub name: Option<String>,
    /// It gets the tool to open other sessions, see [`may_open_sessions`].
    pub opens_sessions: bool,
    /// Somebody opened it to have work shared out. Claude is told so.
    pub is_lead: bool,
    /// First message. Travels as an argument when that is safe, else in
    /// [`NativeCommand::paste_prompt`].
    pub initial_prompt: Option<String>,
    /// What is chosen on this machine. The project may have its own way.
    pub sign_in: SignIn,
}

/// Told to a session that somebody opened as a lead. They only type what they
/// want, and without this Claude does all of it alone.
#[cfg(feature = "native-pty")]
const LEADS: &str = "You are the lead of this session. The person opened a lead to have work \
    shared out: they only say what they want, and you decide how to split it, without asking \
    them who does what. When there are two or more separate tasks, open a session with \
    open_session for each one, also when they are small, and do none of them yourself. One big \
    task you split into parts that can go on at the same time. Only a single small task or a \
    question you do yourself. Each session takes memory of its own: unless they ask for more, \
    open at most five, and give one session several tasks when there are more. The sessions \
    work in the same folder as you: give no two of them the same files, and ask each one to \
    send you its result with SendMessage. Then check the results and tell the person what is \
    done and what is not.";

/// Add to the instructions that Claude gets. It only reads the last flag, which
/// may be one of the person's own.
#[cfg(feature = "native-pty")]
fn instruct(args: &mut Vec<String>, text: &str) {
    const FLAG: &str = "--append-system-prompt";
    match args.iter().rposition(|arg| arg == FLAG) {
        Some(at) if at + 1 < args.len() => {
            args[at + 1].push_str("\n\n");
            args[at + 1].push_str(text);
        }
        _ => args.extend([FLAG.to_string(), text.to_string()]),
    }
}

/// Whether Claude can open other sessions from this one: from any that nobody
/// opened for a task of its own, and that runs without a level of permissions.
/// A lead may do so always.
pub fn may_open_sessions(session: &ChatSession, level: Option<&str>) -> bool {
    session.is_lead || (session.parent_session_id.is_none() && level.is_none())
}

/// Resume `saved` when Claude still has its transcript, else start a new
/// conversation with a new id. `--resume` with an unknown id ends at once,
/// and `--session-id` with a known one is refused.
pub fn session_start(
    working_dir: &Path,
    saved: Option<&str>,
    runtime: &AgentBackendRuntime,
    resolved_env: Option<&ResolvedEnv>,
) -> SessionStart {
    let config_dir = claude_config_dir(runtime, resolved_env);
    let found = saved.filter(|id| {
        let dir = config_dir.as_deref();
        !id.is_empty() && dir.is_some_and(|dir| claude_transcript_exists(working_dir, id, dir))
    });
    match found {
        Some(id) => SessionStart {
            session_id: id.to_string(),
            resume: true,
            fork_of: None,
        },
        None => SessionStart {
            session_id: uuid::Uuid::new_v4().to_string(),
            resume: false,
            fork_of: None,
        },
    }
}

/// Whether Claude has a transcript of `session_id` for this folder.
pub fn claude_transcript_exists(working_dir: &Path, session_id: &str, config_dir: &Path) -> bool {
    transcript_of(working_dir, session_id, config_dir).is_some()
}

/// The transcript of `session_id` for this folder, if there is one.
pub(super) fn transcript_of(
    working_dir: &Path,
    session_id: &str,
    config_dir: &Path,
) -> Option<PathBuf> {
    let path = |dir: &str| naming::claude_transcript_path_in(config_dir, dir, session_id);
    let there = |path: PathBuf| path.is_file().then_some(path);
    // Claude names the folder after its own cwd, which has no symlinks.
    there(path(&working_dir.to_string_lossy())).or_else(|| there(path(&real_name(working_dir)?)))
}

/// Without symlinks.
pub(super) fn real_name(dir: &Path) -> Option<String> {
    Some(crate::path::plain(&dir.canonicalize().ok()?))
}

/// The config folder the session will use: its account's, else the user's.
pub fn claude_config_dir(
    runtime: &AgentBackendRuntime,
    resolved_env: Option<&ResolvedEnv>,
) -> Option<PathBuf> {
    const KEY: &str = crate::claude_accounts::CLAUDE_CONFIG_DIR_ENV;
    let from_backend = runtime.env.iter().rev().find(|(key, _)| key == KEY);
    let from_env = match (from_backend, resolved_env.and_then(|env| env.vars.get(KEY))) {
        (Some((_, dir)), _) => Some(dir.into()),
        (None, Some(dir)) => dir.as_ref().map(OsString::from),
        (None, None) => std::env::var_os(KEY),
    };
    let account = runtime.claude_config_dir.clone();
    account
        .or_else(|| from_env.filter(|dir| !dir.is_empty()).map(PathBuf::from))
        .or_else(|| dirs::home_dir().map(|home| home.join(".claude")))
}

pub async fn build_native_claude(p: NativeClaudeParams) -> Result<NativeCommand, String> {
    let claude = found(&p).await?;
    build_with(p, claude, Machine::here()).await
}

async fn found(p: &NativeClaudeParams) -> Result<shim::Program, String> {
    let claude = resolve_claude_path().await;
    let claude = shim::installed(claude, &p.working_dir, p.resolved_env.as_ref())?;
    shim::resolve(&claude)
}

/// What the program of a session is asked about itself, see
/// [`offers`](super::offers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Models,
    Servers,
}

/// The `claude` that [`build_native_claude`] would start, with the same
/// folder, environment, sign-in and limits, to be asked instead of opened. It
/// has no conversation and runs no hook.
pub async fn question(p: NativeClaudeParams, about: About) -> Result<NativeCommand, String> {
    let claude = found(&p).await?;
    build_for(p, claude, Machine::here(), Some(about)).await
}

/// Only what it is asked with. Of the person's own flags those stay that say
/// where servers and settings come from.
fn asking(mut p: NativeClaudeParams, about: About) -> NativeClaudeParams {
    const SOURCES: &[&str] = &[
        "--mcp-config",
        "--strict-mcp-config",
        "--plugin-dir",
        "--setting-sources",
        "--settings",
    ];
    let has_servers = about == About::Servers;
    let stays = |name: &str| {
        let name = name.trim();
        let flag = name.split_once('=').map_or(name, |(flag, _)| flag);
        SOURCES.contains(&flag) && (has_servers || !flag.ends_with("mcp-config"))
    };
    p.settings
        .extra_claude_flags
        .retain(|(name, _)| stays(name));
    p.settings.mcp_config = p.settings.mcp_config.filter(|_| has_servers);
    p.custom_instructions = None;
    p.name = None;
    p.opens_sessions = false;
    p.is_lead = false;
    p.initial_prompt = None;
    p.agent_identity = None;
    p.sign_in.ask = false;
    p.sign_in.in_terminal = false;
    p
}

fn asking_args(args: Vec<String>, about: About) -> Vec<String> {
    const DRIVEN: [&str; 6] = [
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
    ];
    // Without a server it answers at once.
    let alone = (about == About::Models).then_some("--strict-mcp-config");
    let more = DRIVEN.into_iter().chain(alone).map(str::to_string);
    hook::without_hooks(args).into_iter().chain(more).collect()
}

/// What the operating system allows.
#[derive(Debug, Clone, Default)]
struct Machine {
    /// This process belongs to root.
    root: bool,
    /// Longest command line, in UTF-16 units.
    command_line: Option<usize>,
    /// Whether Claude Code was used here before, for tests.
    is_set_up: Option<bool>,
    windows: Option<Windows>,
}

impl Machine {
    fn here() -> Self {
        Self {
            root: is_root(),
            command_line: cfg!(windows).then_some(command_line::WINDOWS_LIMIT),
            is_set_up: None,
            windows: cfg!(windows).then(Windows::here),
        }
    }
}

fn session_args(session: SessionStart) -> Vec<String> {
    let new = |id| ["--session-id".to_string(), id];
    match (session.fork_of, session.resume) {
        (Some(old), _) => {
            let old = ["--resume".to_string(), old, FORK_FLAG.to_string()];
            old.into_iter().chain(new(session.session_id)).collect()
        }
        (None, true) => vec!["--resume".to_string(), session.session_id],
        (None, false) => new(session.session_id).into(),
    }
}

/// The id of the new conversation, when these are the arguments of a fork.
#[cfg(feature = "native-pty")]
pub(super) fn fork_id(args: &[OsString]) -> Option<String> {
    let mut args = args.iter().skip_while(|arg| *arg != FORK_FLAG).skip(1);
    args.next().filter(|flag| *flag == "--session-id")?;
    Some(args.next()?.to_str()?.to_string())
}

fn is_root() -> bool {
    #[cfg(unix)]
    {
        // SAFETY: geteuid has no preconditions and cannot fail.
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(not(unix))]
    false
}

/// [`build_native_claude`] for a known `claude` and machine.
async fn build_with(
    p: NativeClaudeParams,
    claude: shim::Program,
    machine: Machine,
) -> Result<NativeCommand, String> {
    build_for(p, claude, machine, None).await
}

/// `about`: it is only asked, see [`question`].
async fn build_for(
    p: NativeClaudeParams,
    claude: shim::Program,
    machine: Machine,
    about: Option<About>,
) -> Result<NativeCommand, String> {
    let p = match about {
        Some(about) => asking(p, about),
        None => p,
    };
    let shell_env;
    let resolved_env = match &p.resolved_env {
        Some(env) => env,
        None => {
            crate::env::wait_for_shell_env_probe().await;
            shell_env = crate::env::enriched_env();
            &shell_env
        }
    };
    let trust = crate::code_trust::for_spawn(&p.working_dir, Some(resolved_env));
    let settings = &*crate::code_trust::agent::claude_settings(&p.settings, trust);
    let runtime = &settings.backend_runtime;
    let chosen = p.permission.is_some() || settings.review_session || settings.plan_mode;
    let own_flag = permission_flag_of(&settings.extra_claude_flags);
    let permission_mode = if chosen || !trust.is_trusted() {
        PermissionMode::Limited
    } else {
        match chosen_mode(own_flag, p.open_mode) {
            // Claude refuses to bypass permissions as root and exits.
            PermissionMode::Bypass
                if own_flag.is_none()
                    && machine.root
                    && !says_sandbox(&p.working_dir, resolved_env, &claude) =>
            {
                PermissionMode::AutoRoot
            }
            mode => mode,
        }
    };
    let args = native_args(&p, settings, permission_mode);
    let args = crate::code_trust::agent::claude_args(args, trust, || {
        crate::code_trust::agent::claude_plugins(runtime, Some(resolved_env))
    })?;
    let dir = &p.working_dir;
    let config_dir = claude_config_dir(runtime, Some(resolved_env));
    let SignIn {
        key,
        ask,
        in_terminal,
    } = match sign_in::project_chooses(runtime, resolved_env, dir, trust) {
        true => SignIn::default(),
        false => p.sign_in.clone(),
    };
    let key = key?;
    let may_be_out = key.is_none() && sign_in::can_tell(config_dir.as_deref(), resolved_env);
    let ask = ask && may_be_out;
    let is_set_up = || {
        let known = machine.is_set_up;
        known.unwrap_or_else(|| sign_in::is_set_up(config_dir.as_deref()))
    };
    let in_terminal = in_terminal && may_be_out;
    let login = in_terminal && is_set_up();
    // One that was never used asks for a sign-in by itself.
    let asks_itself = in_terminal && !login;
    let status_args = ask.then(|| sign_in::status_args(&claude.leading_args));
    let args = match &key {
        Some(key) => {
            let project = sign_in::project_files(dir, trust);
            sign_in::add_key(args, key, config_dir.as_deref(), &project, resolved_env)?
        }
        None => args,
    };
    #[cfg(feature = "native-pty")]
    let reaches_us = about.is_none() && {
        let config_dir = config_dir.as_deref();
        super::chat::avoids_proxies(config_dir, dir, &claude, &args, resolved_env).await
    };
    #[cfg(feature = "native-pty")]
    let http_hooks = reaches_us.then(super::chat::hooks).unwrap_or_default();
    #[cfg(not(feature = "native-pty"))]
    let http_hooks: Vec<hook::Hook> = Vec::new();
    let program = hook::own_program().filter(|_| about.is_none());
    let args = hook::add_to_settings(args, program.as_deref(), !http_hooks.is_empty());
    let mut args = hook::add_hooks(args, &http_hooks);
    #[cfg_attr(not(feature = "native-pty"), allow(unused_mut))]
    let mut has_tool = false;
    #[cfg(feature = "native-pty")]
    if reaches_us {
        let config = p.opens_sessions.then(super::lead::mcp_config).flatten();
        has_tool = config.is_some();
        args.extend(config.into_iter().flat_map(|c| ["--mcp-config".into(), c]));
        // Without the tool it would look for one that is not there.
        if has_tool && p.is_lead {
            instruct(&mut args, LEADS);
        }
    }
    // The session flag takes one value, so the prompt can follow it.
    let session = match about {
        Some(about) => {
            args = asking_args(args, about);
            Vec::new()
        }
        None => session_args(p.session),
    };
    let leading = claude.leading_args.into_iter();
    let mut args: Vec<String> = leading.chain(args).chain(session).collect();
    let room = match machine.command_line {
        Some(limit) => limit
            .checked_sub(command_line::units(&claude.program, &args))
            .ok_or(TOO_LONG)?,
        None => usize::MAX,
    };
    // Claude would begin before it is connected to its tool.
    let room = if has_tool { 0 } else { room };
    let login = login && p.initial_prompt.is_none();
    let (prompt, paste_prompt) = place_prompt(p.initial_prompt, room);
    args.extend(prompt);
    args.extend(login.then(|| sign_in::LOGIN.to_string()));

    crate::missing_cli::precheck_cwd(&p.working_dir)?;
    let mut cmd = build_agent_command(&claude.program, &args, &p.working_dir, Some(resolved_env))
        .await
        .command;

    // An account or backend chosen for this session wins over what the user
    // exported for the default one.
    if runtime.claude_config_dir.is_some() || !runtime.env.is_empty() || key.is_some() {
        crate::process::remove_claude_credentials(&mut cmd);
    }
    if let Some(key) = &key {
        sign_in::only_this_key(&mut cmd, key, resolved_env);
    }
    runtime.apply_to_command(&mut cmd);
    if settings.disable_1m_context {
        cmd.env("CLAUDE_CODE_DISABLE_1M_CONTEXT", "1");
    }
    if settings.model.is_some() {
        // "opus" means the version the picker shows.
        let elsewhere = !runtime.env.is_empty() || key.is_some_and(|key| !key.is_anthropic());
        model_aliases::apply_pinned_model_aliases(&mut cmd, elsewhere);
    }
    apply_hook_bridge_env(&mut cmd, settings.hook_bridge.as_ref());
    if let Some(env) = &p.ws_env {
        env.apply(&mut cmd);
    }
    crate::child_run::apply_agent_identity(&mut cmd, p.agent_identity.as_ref());
    crate::process::remove_claude_session_stamps(&mut cmd);
    crate::agent::usage_data::apply(&mut cmd);
    if let Some(windows) = &machine.windows {
        windows.prepare(&mut cmd, config_dir.as_deref());
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");

    let (env, env_remove) = changed_env(cmd.as_std());
    if let Some(args) = status_args {
        // Code that is not trusted has no part in the question either.
        let home = dirs::home_dir().filter(|_| !trust.is_trusted());
        let dir = home.as_ref().unwrap_or(&p.working_dir);
        let status = build_agent_command(&claude.program, &args, dir, Some(resolved_env)).await;
        let mut status = status.command;
        status.envs(env.iter().map(|(key, value)| (key, value)));
        for key in &env_remove {
            status.env_remove(key);
        }
        sign_in::check(status).await?;
    }
    Ok(NativeCommand {
        program: cmd.as_std().get_program().to_os_string(),
        args: cmd.as_std().get_args().map(OsStr::to_os_string).collect(),
        cwd: p.working_dir,
        env,
        env_remove,
        paste_prompt,
        permission_mode,
        signs_in: login || asks_itself,
        other: None,
    })
}

/// What the person chose: with a flag of their own, which is passed instead of
/// ours, or for all sessions.
fn chosen_mode(own_flag: Option<bool>, open_mode: OpenMode) -> PermissionMode {
    match own_flag {
        Some(true) => PermissionMode::Bypass,
        None if open_mode != OpenMode::Cli => PermissionMode::Bypass,
        _ => PermissionMode::Cli,
    }
}

/// The same for an agent that is not Claude. `None` when the session is
/// limited to less: no other agent keeps to those limits.
#[cfg(feature = "native-pty")]
pub(super) fn mode_for_others(p: &NativeClaudeParams) -> Option<PermissionMode> {
    let settings = &p.settings;
    let limited = p.permission.is_some() || settings.review_session || settings.plan_mode;
    let own_flag = permission_flag_of(&settings.extra_claude_flags);
    (!limited).then(|| chosen_mode(own_flag, p.open_mode))
}

/// Whether the person exports `IS_SANDBOX=1`, which allows root to bypass
/// permissions. Only they can say that about their machine: never set it here.
fn says_sandbox(dir: &Path, env: &ResolvedEnv, claude: &shim::Program) -> bool {
    const KEY: &str = "IS_SANDBOX";
    // A nix devshell gets this process's environment, not the resolved one.
    let in_nix = crate::env_provider::nix_develop_command_wrap(dir, env, &claude.program, &[]);
    match env.vars.get(KEY).filter(|_| in_nix.is_none()) {
        Some(value) => value.as_deref() == Some("1"),
        None => std::env::var_os(KEY).is_some_and(|value| value == "1"),
    }
}

/// Whether `name` is a flag that sets the permission mode.
fn is_permission_flag(name: &str) -> bool {
    let name = name.trim();
    let flag = name.split_once('=').map_or(name, |(flag, _)| flag);
    flag == PERMISSION_FLAG || flag == BYPASS_FLAG
}

/// The person's own permission flag: `None` without one, else whether it
/// bypasses permissions.
fn permission_flag_of(flags: &[(String, Option<String>)]) -> Option<bool> {
    let mut own = flags.iter().filter(|(name, _)| is_permission_flag(name));
    let (name, value) = own.next_back()?;
    let bypasses = |text: &str| text.contains("bypassPermissions");
    Some(name.starts_with(BYPASS_FLAG) || bypasses(name) || value.as_deref().is_some_and(bypasses))
}

pub(super) type EnvChanges = (Vec<(OsString, OsString)>, Vec<OsString>);

/// What `cmd` sets and removes.
pub(super) fn changed_env(cmd: &std::process::Command) -> EnvChanges {
    let mut env = Vec::new();
    let mut env_remove = Vec::new();
    for (key, value) in cmd.get_envs() {
        match value {
            Some(value) => env.push((key.to_os_string(), value.to_os_string())),
            None => env_remove.push(key.to_os_string()),
        }
    }
    (env, env_remove)
}

/// The session's flags without hooks, session id and prompt.
fn native_args(
    p: &NativeClaudeParams,
    settings: &AgentSettings,
    permission_mode: PermissionMode,
) -> Vec<String> {
    let own_flag = permission_flag_of(&settings.extra_claude_flags).is_some();
    let mut args = Vec::new();
    if let Some(name) = &p.name {
        args.extend(["--name".to_string(), name.clone()]);
    }
    if permission_mode == PermissionMode::Bypass && !own_flag {
        args.push(BYPASS_FLAG.to_string());
    }
    let mut add = |flag: &str, value: String| args.extend([flag.to_string(), value]);
    let tools = p.permission.as_deref().unwrap_or_default();
    let review = args::is_review_session(settings, tools);
    let capped = review || p.permission.is_some();
    let bypass = !review && crate::permissions::is_bypass_tools(tools);
    if permission_mode == PermissionMode::AutoRoot {
        add(PERMISSION_FLAG, "auto".to_string());
    } else if capped || settings.plan_mode {
        let mode = args::permission_mode(settings.plan_mode, bypass);
        add(PERMISSION_FLAG, mode.to_string());
    }
    if let Some(json) = settings_json(settings, tools, capped) {
        add("--settings", json);
    }
    if let Some(config) = &settings.mcp_config {
        add("--mcp-config", config.clone());
    }
    if let Some(model) = &settings.model {
        add("--model", model.clone());
    }
    if let Some(effort) = &settings.effort
        && ["low", "medium", "high", "xhigh", "max"].contains(&effort.as_str())
    {
        add("--effort", effort.clone());
    }
    if !tools.is_empty() && !crate::permissions::is_bypass_tools(tools) {
        add("--allowedTools", tools.join(","));
    }
    let custom = p.custom_instructions.as_deref();
    if let Some(instructions) = settings.instructions(custom, p.session.resume) {
        add("--append-system-prompt", instructions);
    }
    let mut extra = interactive_flags(
        crate::permissions::extra_flags_for_session(review, &settings.extra_claude_flags).to_vec(),
    );
    if permission_mode == PermissionMode::Limited {
        // A flag for every session does not widen a level chosen for this one.
        extra.retain(|(name, _)| !is_permission_flag(name));
    }
    for dir in &settings.additional_dirs {
        let given = extra
            .iter()
            .any(|(name, value)| name == "--add-dir" && value.as_ref() == Some(dir));
        if !given {
            add("--add-dir", dir.clone());
        }
    }
    for (name, value) in extra {
        args.push(name);
        args.extend(value);
    }
    args
}

/// The app's own entries for `--settings`: the hooks of its bridge, and for a
/// capped session the rules that keep the user's `allow` list from widening
/// it.
fn settings_json(settings: &AgentSettings, tools: &[String], capped: bool) -> Option<String> {
    let own = AgentSettings {
        fast_mode: false,
        thinking_enabled: false,
        ..settings.clone()
    };
    let json = args::build_settings_json(&own, tools)?;
    if capped {
        return Some(json);
    }
    let mut json: serde_json::Value = serde_json::from_str(&json).ok()?;
    json.as_object_mut()?.remove("permissions");
    let empty = json.as_object().is_some_and(|entries| entries.is_empty());
    (!empty).then(|| json.to_string())
}

/// Drop the flags that only mean something in print mode, or that would turn
/// it on, from the user's extra flags.
fn interactive_flags(flags: Vec<(String, Option<String>)>) -> Vec<(String, Option<String>)> {
    const PRINT_ONLY: &[&str] = &[
        "--print",
        "--output-format",
        "--input-format",
        "--include-partial-messages",
        "--include-hook-events",
        "--replay-user-messages",
        "--permission-prompt-tool",
        "--json-schema",
        "--max-turns",
        "--max-budget-usd",
        "--no-session-persistence",
        // The session is chosen by `session_start`.
        "--session-id",
        "--resume",
        "--continue",
        "--fork-session",
    ];
    flags
        .into_iter()
        .filter(|(name, _)| {
            let name = name.trim();
            if let Some(long) = name.strip_prefix("--") {
                let long = long.split(['=', ' ']).next().unwrap_or_default();
                return !PRINT_ONLY.iter().any(|flag| &flag[2..] == long);
            }
            // `-p`, also grouped with others; `-r` and `-c` pick a session.
            !(name.starts_with('-') && name.contains(['p', 'r', 'c']))
        })
        .collect()
}

/// Where the first message goes: on the command line, which has `room` UTF-16
/// units left, or typed in later.
///
/// A single word could name a subcommand (`claude update`), and a leading
/// dash an option. Neither can happen in a paste.
fn place_prompt(prompt: Option<String>, room: usize) -> (Option<String>, Option<String>) {
    let Some(prompt) = prompt.filter(|p| !p.trim().is_empty()) else {
        return (None, None);
    };
    let text = prompt.trim();
    let arg = [text.to_string()];
    let fits = text.len() <= MAX_ARGV_PROMPT
        && command_line::units(OsStr::new(""), &arg) <= room
        && !text.starts_with('-')
        && !text.contains('\0')
        && text.contains(char::is_whitespace);
    if fits {
        let [arg] = arg;
        (Some(arg), None)
    } else {
        (None, Some(prompt))
    }
}

/// [`build_native_claude`] with a stand-in for `claude`.
#[cfg(all(test, unix, feature = "native-pty"))]
pub(super) async fn build_for_test(
    p: NativeClaudeParams,
    claude: OsString,
) -> Result<NativeCommand, String> {
    let program = shim::Program {
        program: claude,
        leading_args: Vec::new(),
    };
    build_with(p, program, Machine::default()).await
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
