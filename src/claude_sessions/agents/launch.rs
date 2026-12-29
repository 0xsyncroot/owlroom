//! Starts Codex or Antigravity in a session: their own programs, with only
//! flags for this one run. Nothing in their settings is changed.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::hook::{self, HOOK_FLAG};
use super::super::launch::{NativeClaudeParams, changed_env, mode_for_others};
use super::super::offers::ModelChoice;
use super::super::{NativeCommand, PermissionMode, command_line, shim};
use super::{Seat, SessionAgent};
use crate::agent::environment::build_agent_command;
use crate::agent::{resolve_agy_path, resolve_codex_path};
use crate::env_provider::ResolvedEnv;

/// Why a session has to stay with Claude: no other agent keeps to the limits
/// that it has.
pub const LIMITED: &str = "AGENT_NEEDS_FULL_ACCESS";
/// Neither of the others can leave out what the code of a fork brings along.
pub const UNTRUSTED: &str = "AGENT_NEEDS_TRUSTED_CODE";

const TOO_LONG: &str = "can't start here: this session's instructions are too long for a Windows command \
     line. Shorten the repository's instructions.";

const HOOK_TIMEOUT_SECS: u64 = 5;

/// Why another agent than Claude can't run with what the session is allowed to
/// do. `trusted`: its code may run its own programs.
pub fn why_not(p: &NativeClaudeParams, trusted: bool) -> Option<&'static str> {
    if !trusted {
        return Some(UNTRUSTED);
    }
    mode_for_others(p).is_none().then_some(LIMITED)
}

/// Whether there is a program to start.
pub async fn is_installed(agent: SessionAgent) -> bool {
    match program(agent).await {
        Some(path) => path.is_file(),
        None => false,
    }
}

pub(super) async fn program(agent: SessionAgent) -> Option<PathBuf> {
    let found = match agent {
        SessionAgent::Claude => crate::agent::resolve_claude_path().await,
        SessionAgent::Codex => resolve_codex_path().await,
        SessionAgent::Antigravity => resolve_agy_path().await,
    };
    let path = PathBuf::from(found);
    path.is_absolute().then_some(path)
}

/// The command that opens `agent` in the place of Claude. Its conversation is
/// not touched, see [`Seat::take`].
pub async fn build(
    agent: SessionAgent,
    p: NativeClaudeParams,
    env: &ResolvedEnv,
    seat: &Seat,
) -> Result<NativeCommand, String> {
    let trust = crate::code_trust::for_spawn(&p.working_dir, Some(env));
    if let Some(why) = why_not(&p, trust.is_trusted()) {
        return Err(why.into());
    }
    let permission_mode = mode_for_others(&p).ok_or(LIMITED)?;
    let program = installed(agent).await?;
    crate::missing_cli::precheck_cwd(&p.working_dir)?;
    let start = Start {
        program: &program.program,
        leading: &program.leading_args,
        p: &p,
        env,
    };
    let hook = hook::own_program().map(|own| hook_command(&own));
    let asks_nothing = permission_mode == PermissionMode::Bypass;
    let own = seat.own.as_ref().map(|(id, _)| id.as_str());
    let args = match agent {
        SessionAgent::Claude => return Err("not another agent".into()),
        SessionAgent::Codex => {
            let handover = seat.handover_path();
            codex(&start, hook, own, asks_nothing, &handover, &seat.model).await
        }
        SessionAgent::Antigravity => {
            let texts = [
                p.custom_instructions.clone(),
                Some(pointer(&seat.handover_path())),
            ];
            let texts: Vec<String> = texts.into_iter().flatten().collect();
            let folder = seat.own_folder();
            antigravity_folder(&folder, &texts.join("\n\n"), hook, own.is_some())
                .map_err(|e| e.to_string())?;
            antigravity(&p, &folder, own, asks_nothing, &seat.model)
        }
    };
    let mut cmd = start.command(&args).await;
    if let Some(env) = &p.ws_env {
        env.apply(&mut cmd);
    }
    crate::child_run::apply_agent_identity(&mut cmd, p.agent_identity.as_ref());
    crate::process::remove_claude_session_stamps(&mut cmd);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    let (env, env_remove) = changed_env(cmd.as_std());
    let program = cmd.as_std().get_program().to_os_string();
    let args: Vec<_> = cmd.as_std().get_args().map(OsStr::to_os_string).collect();
    let texts: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().into())
        .collect();
    if cfg!(windows) && command_line::units(&program, &texts) > command_line::WINDOWS_LIMIT {
        return Err(format!("{} {TOO_LONG}", agent.name()));
    }
    Ok(NativeCommand {
        program,
        args,
        env,
        env_remove,
        paste_prompt: p.initial_prompt,
        permission_mode,
        signs_in: false,
        other: None,
        cwd: p.working_dir,
    })
}

async fn installed(agent: SessionAgent) -> Result<shim::Program, String> {
    let missing = || crate::missing_cli::format_err(agent.program());
    let program = program(agent).await.ok_or_else(missing)?;
    shim::resolve(program.as_os_str()).map_err(|_| {
        let (name, path) = (agent.name(), program.display());
        format!("{name} is installed as a script that can't be started here: {path}")
    })
}

/// The program that a session of `agent` runs, in the same folder and with
/// the same environment, to be asked about itself. See
/// [`offers`](super::super::offers).
pub async fn question(
    agent: SessionAgent,
    p: NativeClaudeParams,
    env: &ResolvedEnv,
) -> Result<NativeCommand, String> {
    let trust = crate::code_trust::for_spawn(&p.working_dir, Some(env));
    if !trust.is_trusted() {
        return Err(UNTRUSTED.into());
    }
    let program = installed(agent).await?;
    crate::missing_cli::precheck_cwd(&p.working_dir)?;
    let start = Start {
        program: &program.program,
        leading: &program.leading_args,
        p: &p,
        env,
    };
    let args = match agent {
        SessionAgent::Claude => return Err("not another agent".into()),
        SessionAgent::Codex => vec!["app-server".to_string()],
        SessionAgent::Antigravity => Vec::new(),
    };
    let mut cmd = start.command(&args).await;
    if let Some(env) = &p.ws_env {
        env.apply(&mut cmd);
    }
    crate::process::remove_claude_session_stamps(&mut cmd);
    cmd.env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    let (env, env_remove) = changed_env(cmd.as_std());
    Ok(NativeCommand {
        program: cmd.as_std().get_program().to_os_string(),
        args: cmd.as_std().get_args().map(OsStr::to_os_string).collect(),
        env,
        env_remove,
        paste_prompt: None,
        permission_mode: PermissionMode::Cli,
        signs_in: false,
        other: None,
        cwd: p.working_dir,
    })
}

struct Start<'a> {
    program: &'a OsStr,
    leading: &'a [String],
    p: &'a NativeClaudeParams,
    env: &'a ResolvedEnv,
}

impl Start<'_> {
    async fn command(&self, args: &[String]) -> tokio::process::Command {
        let args: Vec<String> = self.leading.iter().chain(args).cloned().collect();
        let dir = &self.p.working_dir;
        let built = build_agent_command(self.program, &args, dir, Some(self.env)).await;
        let mut cmd = built.command;
        crate::process::sanitize_codex_subprocess_env(&mut cmd);
        cmd
    }
}

/// Both agents hand it to a shell. Quotes only where they are needed: older
/// versions of Antigravity skip a command with quotes on Windows.
fn hook_command(own: &Path) -> String {
    let own = own.to_string_lossy();
    let is_plain = |c: char| {
        c.is_ascii_alphanumeric() || "/._-".contains(c) || cfg!(windows) && "\\:~".contains(c)
    };
    match own.chars().all(is_plain) {
        true => format!("{own} {HOOK_FLAG}"),
        false => format!("\"{own}\" {HOOK_FLAG}"),
    }
}

fn flag(name: &str, value: impl Into<String>) -> [String; 2] {
    [name.to_string(), value.into()]
}

/// A value of Codex's settings for this run. Texts are written the same in
/// JSON and TOML.
fn setting(key: &str, value: impl std::fmt::Display) -> [String; 2] {
    flag("-c", format!("{key}={value}"))
}

fn extra_dirs(p: &NativeClaudeParams) -> impl Iterator<Item = String> {
    let dirs = p.settings.additional_dirs.iter();
    dirs.flat_map(|dir| flag("--add-dir", dir.to_string()))
}

/// In case that no hook of ours can tell it.
fn pointer(handover: &Path) -> String {
    format!(
        "This session may have been worked on by another agent before you. If that conversation is \
         not in your context, read {} before your first answer, if the file is there.",
        handover.display()
    )
}

async fn codex(
    start: &Start<'_>,
    hook: Option<String>,
    own: Option<&str>,
    asks_nothing: bool,
    handover: &Path,
    chosen: &ModelChoice,
) -> Vec<String> {
    let hook = hook.map(|command| {
        let command = json!(command);
        let run = format!(
            "{{type=\"command\",command={command},timeout={HOOK_TIMEOUT_SECS},additionalContextLimit=0}}"
        );
        // The second one is told who sent a message, see `by_whom`.
        ["SessionStart", "UserPromptSubmit"]
            .map(|event| setting(&format!("hooks.{event}"), format!("[{{hooks=[{run}]}}]")))
            .concat()
    });
    let known = ask_codex(start, hook.as_deref()).await.unwrap_or_else(|e| {
        tracing::warn!(target: "owlroom::pty", "Codex did not say what it knows: {e}");
        CodexKnows::default()
    });
    let mut args: Vec<String> = Vec::new();
    // Without its trust Codex would ask about the hooks in its terminal.
    if let (Some(hook), false) = (hook, known.trust.is_empty()) {
        let trust = known.trust.iter().map(|(key, hash)| {
            let (key, hash) = (json!(key), json!(hash));
            format!("{key}={{trusted_hash={hash}}}")
        });
        let trust = trust.collect::<Vec<_>>().join(",");
        args.extend(hook);
        args.extend(setting("hooks.state", format!("{{{trust}}}")));
    }
    let texts = [
        known.instructions,
        start.p.custom_instructions.clone(),
        Some(pointer(handover)),
    ];
    let texts: Vec<String> = texts.into_iter().flatten().collect();
    args.extend(setting("developer_instructions", json!(texts.join("\n\n"))));
    // Neither a question about updates in the way, nor a server that stays.
    args.extend(setting("check_for_update_on_startup", false));
    args.extend(setting("features.daemon_auto_start", false));
    match asks_nothing {
        true => args.push("--dangerously-bypass-approvals-and-sandbox".into()),
        false => {
            args.extend(flag("--ask-for-approval", "on-request"));
            args.extend(flag("--sandbox", "workspace-write"));
        }
    }
    if let Some(model) = &chosen.model {
        args.extend(flag("--model", model));
        let effort = chosen.effort.as_ref();
        args.extend(
            effort
                .into_iter()
                .flat_map(|level| setting("model_reasoning_effort", json!(level))),
        );
    }
    args.extend(extra_dirs(start.p));
    // After its own flags, which count for all of Codex.
    args.extend(own.map(|id| flag("resume", id)).into_iter().flatten());
    args
}

/// What Codex says about itself before it opens.
#[derive(Default)]
struct CodexKnows {
    /// Our hooks as Codex calls them, and the hash that stands for the text
    /// of each.
    trust: Vec<(String, String)>,
    /// What the person tells it in their settings: ours would replace it.
    instructions: Option<String>,
}

async fn ask_codex(start: &Start<'_>, hook: Option<&[String]>) -> Result<CodexKnows, String> {
    let args = hook.into_iter().flatten().cloned();
    let args: Vec<String> = args.chain(["app-server".into()]).collect();
    let cmd = start.command(&args).await;
    let cwd = start.p.working_dir.to_string_lossy();
    let asks = [
        ("hooks/list", json!({"cwds": [&cwd]})),
        ("config/read", json!({"cwd": &cwd, "includeLayers": false})),
    ];
    let [hooks, settings] = super::ask::codex(cmd, asks).await?;
    let text = settings["config"]["developer_instructions"].as_str();
    let text = text.filter(|text| !text.trim().is_empty());
    Ok(CodexKnows {
        trust: own_hooks(&hooks),
        instructions: text.map(str::to_string),
    })
}

/// Those that came with the flags of this run, and no others.
fn own_hooks(answer: &Value) -> Vec<(String, String)> {
    let all = answer["data"].as_array().into_iter().flatten();
    let hooks = all.flat_map(|of| of["hooks"].as_array().into_iter().flatten());
    let ours = hooks.filter(|hook| {
        let command = hook["command"].as_str();
        hook["source"] == "sessionFlags" && command.is_some_and(|text| text.contains(HOOK_FLAG))
    });
    let known = ours.filter_map(|hook| {
        let text = |key: &str| Some(hook[key].as_str()?.to_string());
        Some((text("key")?, text("currentHash")?))
    });
    known.collect()
}

fn antigravity(
    p: &NativeClaudeParams,
    folder: &Path,
    own: Option<&str>,
    asks_nothing: bool,
    chosen: &ModelChoice,
) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(model) = &chosen.model {
        // It has a model for each level.
        let model = match &chosen.effort {
            Some(level) => format!("{model}-{level}"),
            None => model.clone(),
        };
        args.extend(flag("--model", model));
    }
    if let Some(id) = own {
        args.extend(flag("--conversation", id));
    }
    args.extend(extra_dirs(p));
    args.extend(flag("--add-dir", folder.to_string_lossy()));
    if asks_nothing {
        args.push("--dangerously-skip-permissions".into());
    }
    args
}

/// Antigravity takes hooks and instructions from the folders it works with, so
/// this one has nothing else in it.
fn antigravity_folder(
    folder: &Path,
    instructions: &str,
    hook: Option<String>,
    goes_on: bool,
) -> std::io::Result<()> {
    // A conversation that it goes on with has begun already. The other hook
    // runs before every answer.
    let begins = match goes_on {
        true => "PreInvocation",
        false => "SessionStart",
    };
    let hooks = hook.map(|command| {
        let run = json!([{"type": "command", "command": command, "timeout": HOOK_TIMEOUT_SECS}]);
        json!({begins: run, "Stop": run})
    });
    std::fs::create_dir_all(folder.join(".agents"))?;
    let hooks = json!({"owlroom": hooks.unwrap_or_else(|| json!({}))});
    std::fs::write(folder.join(".agents").join("hooks.json"), hooks.to_string())?;
    std::fs::write(folder.join("AGENTS.md"), instructions)
}

/// What the hook process gives the agent, in the form that `event` wants.
pub(in super::super) fn context_for(agent: SessionAgent, event: &str, text: &str) -> Option<Value> {
    match agent {
        SessionAgent::Claude | SessionAgent::Codex => Some(json!({"hookSpecificOutput": {
            "hookEventName": event, "additionalContext": text,
        }})),
        SessionAgent::Antigravity => {
            Some(json!({"injectSteps": [{"systemMessage": {"systemMessage": text}}]}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::launch::OpenMode;
    use super::*;
    use crate::agent::AgentSettings;

    fn params(change: impl FnOnce(&mut NativeClaudeParams)) -> NativeClaudeParams {
        let mut p = NativeClaudeParams {
            working_dir: "/w".into(),
            session: Default::default(),
            permission: None,
            open_mode: OpenMode::Bypass,
            custom_instructions: Some("Be kind".into()),
            settings: AgentSettings::default(),
            ws_env: None,
            resolved_env: None,
            agent_identity: None,
            name: None,
            opens_sessions: false,
            is_lead: false,
            initial_prompt: None,
            sign_in: Default::default(),
        };
        change(&mut p);
        p
    }

    /// What Claude keeps to, no other agent does.
    #[test]
    fn a_limited_session_stays_with_claude() {
        assert_eq!(why_not(&params(|_| {}), true), None);
        assert_eq!(why_not(&params(|_| {}), false), Some(UNTRUSTED));
        let limited: [fn(&mut NativeClaudeParams); 3] = [
            |p| p.permission = Some(Default::default()),
            |p| p.settings.review_session = true,
            |p| p.settings.plan_mode = true,
        ];
        for limit in limited {
            assert_eq!(why_not(&params(limit), true), Some(LIMITED));
        }
    }

    #[test]
    fn the_others_ask_as_much_as_claude_does() {
        let mode = |change: fn(&mut NativeClaudeParams)| mode_for_others(&params(change));
        assert_eq!(mode(|_| {}), Some(PermissionMode::Bypass));
        assert_eq!(
            mode(|p| p.open_mode = OpenMode::Cli),
            Some(PermissionMode::Cli)
        );
        let own = ModelChoice::default();
        let args =
            |asks_nothing| antigravity(&params(|_| {}), Path::new("/f"), None, asks_nothing, &own);
        // Its hooks and what was said before are in there.
        assert_eq!(args(false), ["--add-dir", "/f"]);
        let skips = "--dangerously-skip-permissions".to_string();
        assert!(args(true).contains(&skips) && !args(false).contains(&skips));
    }

    #[test]
    fn antigravity_has_a_model_for_each_level() {
        let args = |model: &str, effort: Option<&str>| {
            let chosen = ModelChoice {
                model: Some(model.into()),
                effort: effort.map(str::to_string),
            };
            antigravity(&params(|_| {}), Path::new("/f"), None, false, &chosen)[..2].join(" ")
        };
        assert_eq!(
            args("gemini-4-neon", Some("low")),
            "--model gemini-4-neon-low"
        );
        assert_eq!(args("orchestrator", None), "--model orchestrator");
    }

    #[tokio::test]
    async fn codex_gets_flags_for_this_run_only() {
        let (p, env) = (params(|_| {}), ResolvedEnv::default());
        let start = Start {
            // It says nothing about itself: no hook is trusted then.
            program: OsStr::new("/nonexistent/codex"),
            leading: &[],
            p: &p,
            env: &env,
        };
        let handover = Path::new("/c/handover.md");
        let args_with = async |own, asks_nothing, chosen: ModelChoice| {
            let hook = Some("run it".into());
            let args = codex(&start, hook, own, asks_nothing, handover, &chosen).await;
            args.join(" ")
        };
        let args =
            async |own, asks_nothing| args_with(own, asks_nothing, ModelChoice::default()).await;
        let bypass = "--dangerously-bypass-approvals-and-sandbox";
        let free = args(None, true).await;
        assert!(free.contains(bypass) && !free.contains("hooks."), "{free}");
        assert!(free.contains("Be kind") && free.contains("/c/handover.md"));
        let asking = args(Some("c0de"), false).await;
        assert!(!asking.contains(bypass) && asking.contains("--sandbox workspace-write"));
        assert!(asking.ends_with("resume c0de"), "{asking}");
        assert!(!asking.contains("--model"));
        let chosen = ModelChoice {
            model: Some("gpt-6-luna".into()),
            effort: Some("high".into()),
        };
        let chosen = args_with(Some("c0de"), true, chosen).await;
        let model = "--model gpt-6-luna -c model_reasoning_effort=\"high\" resume c0de";
        assert!(chosen.ends_with(model), "{chosen}");
    }

    #[test]
    fn the_hook_is_quoted_only_where_it_must_be() {
        let plain = hook_command(Path::new("/opt/owlroom/owlroom-app"));
        assert_eq!(plain, format!("/opt/owlroom/owlroom-app {HOOK_FLAG}"));
        let quoted = hook_command(Path::new("/opt/owl room/app"));
        assert_eq!(quoted, format!("\"/opt/owl room/app\" {HOOK_FLAG}"));
    }

    #[test]
    fn only_our_own_hook_is_trusted() {
        let command = format!("\"/opt/owl room\" {HOOK_FLAG}");
        let hook = |source: &str, command: &str| json!({"source": source, "command": command, "key": source, "currentHash": "h"});
        let answer = json!({"data": [{"hooks": [
            hook("sessionFlags", &command),
            hook("sessionFlags", "theirs"),
            hook("project", &command),
        ]}]});
        assert_eq!(own_hooks(&answer), [("sessionFlags".into(), "h".into())]);
        assert!(own_hooks(&json!({})).is_empty());
    }

    #[test]
    fn antigravity_reads_its_hooks_and_instructions_in_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let hooks = |hook: Option<&str>, goes_on| {
            let hook = hook.map(str::to_string);
            antigravity_folder(dir.path(), "read this", hook, goes_on).unwrap();
            let text = std::fs::read_to_string(dir.path().join(".agents/hooks.json")).unwrap();
            let hooks: Value = serde_json::from_str(&text).unwrap();
            let names = hooks["owlroom"].as_object().unwrap().keys().cloned();
            names.collect::<Vec<_>>()
        };
        assert_eq!(hooks(Some("run it"), false), ["SessionStart", "Stop"]);
        assert_eq!(hooks(Some("run it"), true), ["PreInvocation", "Stop"]);
        // Without a hook it still knows where to read.
        assert!(hooks(None, true).is_empty());
        let told = std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
        assert_eq!(told, "read this");
    }
}
