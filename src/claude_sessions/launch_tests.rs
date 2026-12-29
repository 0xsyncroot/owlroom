use super::*;
use crate::claude_sign_in::{KeyInUse, SIGNED_OUT};
use crate::env_provider::types::EnvMap;
use serde_json::{Value, json};

const GATEWAY: &[(&str, &str)] = &[
    ("ANTHROPIC_BASE_URL", "http://10.0.0.1:4000"),
    ("ANTHROPIC_AUTH_TOKEN", "team-token"),
    // Not Anthropic's format, as gateways hand out.
    ("ANTHROPIC_API_KEY", "sk-gateway-1"),
    ("ANTHROPIC_CUSTOM_HEADERS", "X-Team: ba"),
    ("CLAUDE_CODE_OAUTH_TOKEN", "oauth"),
    ("AWS_BEARER_TOKEN_BEDROCK", "aws"),
    ("ANTHROPIC_FOUNDRY_API_KEY", "foundry"),
    ("CLAUDE_CODE_DISABLE_1M_CONTEXT", "1"),
];

fn resolved(vars: &[(&str, &str)]) -> ResolvedEnv {
    let vars: EnvMap = vars
        .iter()
        .map(|(k, v)| (k.to_string(), Some(v.to_string())))
        .collect();
    ResolvedEnv {
        vars,
        sources: Vec::new(),
    }
}

fn params(dir: &Path, env: &[(&str, &str)]) -> NativeClaudeParams {
    NativeClaudeParams {
        working_dir: dir.to_path_buf(),
        session: SessionStart {
            session_id: "11111111-2222-4333-8444-555555555555".into(),
            resume: false,
            fork_of: None,
        },
        permission: None,
        open_mode: OpenMode::Cli,
        custom_instructions: None,
        settings: AgentSettings::default(),
        ws_env: None,
        resolved_env: Some(resolved(env)),
        agent_identity: None,
        name: None,
        opens_sessions: false,
        is_lead: false,
        initial_prompt: None,
        sign_in: SignIn::default(),
    }
}

async fn build(p: NativeClaudeParams) -> NativeCommand {
    build_as(p, false).await
}

async fn build_as(p: NativeClaudeParams, root: bool) -> NativeCommand {
    let claude = shim::Program {
        program: "/opt/claude".into(),
        leading_args: Vec::new(),
    };
    let machine = Machine {
        root,
        ..Machine::default()
    };
    build_with(p, claude, machine).await.unwrap()
}

fn args(cmd: &NativeCommand) -> Vec<String> {
    let args = cmd.args.iter();
    args.map(|a| a.to_string_lossy().into_owned()).collect()
}

fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == flag)?;
    args.get(at + 1).map(String::as_str)
}

fn env<'a>(cmd: &'a NativeCommand, key: &str) -> Option<&'a str> {
    let found = cmd.env.iter().find(|(k, _)| k == key);
    found.map(|(_, v)| v.to_str().unwrap())
}

/// Settings as the app's defaults would fill them, minus what a caller only
/// sets on purpose.
fn app_defaults() -> AgentSettings {
    AgentSettings {
        fast_mode: true,
        thinking_enabled: true,
        chrome_enabled: true,
        ..AgentSettings::default()
    }
}

#[test]
fn sessions_open_with_permissions_bypassed_unless_told_otherwise() {
    for value in [None, Some("bypass"), Some(""), Some("other")] {
        assert_eq!(OpenMode::from_setting(value), OpenMode::Bypass);
    }
    assert_eq!(OpenMode::from_setting(Some("cli")), OpenMode::Cli);
}

#[tokio::test]
async fn a_default_session_adds_one_permission_flag() {
    let dir = tempfile::tempdir().unwrap();
    let bypass: &[&str] = &["--dangerously-skip-permissions"];
    let auto: &[&str] = &["--permission-mode", "auto"];
    // root, IS_SANDBOX, setting, expected flag, what the UI is told
    for (root, sandbox, open_mode, flag, told) in [
        (false, "0", OpenMode::Bypass, bypass, PermissionMode::Bypass),
        (true, "0", OpenMode::Bypass, auto, PermissionMode::AutoRoot),
        (true, "1", OpenMode::Bypass, bypass, PermissionMode::Bypass),
        (true, "0", OpenMode::Cli, &[], PermissionMode::Cli),
        (false, "0", OpenMode::Cli, &[], PermissionMode::Cli),
    ] {
        let mut p = params(dir.path(), &[("IS_SANDBOX", sandbox)]);
        p.open_mode = open_mode;
        p.settings = app_defaults();
        let cmd = build_as(p, root).await;
        let got = args(&cmd);
        assert_eq!(cmd.permission_mode, told);
        // Only ever what the person exported.
        assert_eq!(env(&cmd, "IS_SANDBOX"), Some(sandbox));
        let id = "11111111-2222-4333-8444-555555555555";
        let hooks = after(&got, "--settings").unwrap();
        let rest = ["--settings", hooks, "--session-id", id];
        assert_eq!(got, [flag, rest.as_slice()].concat());
        assert!(!hooks.contains("permissions"));
    }
}

#[tokio::test]
async fn the_persons_own_permission_flag_replaces_ours() {
    let dir = tempfile::tempdir().unwrap();
    let flags = |args: &[String]| args.iter().filter(|a| is_permission_flag(a)).count();
    for (name, value, told) in [
        ("--permission-mode", Some("plan"), PermissionMode::Cli),
        (
            "--permission-mode",
            Some("bypassPermissions"),
            PermissionMode::Bypass,
        ),
        ("--permission-mode=acceptEdits", None, PermissionMode::Cli),
        (
            "--dangerously-skip-permissions",
            None,
            PermissionMode::Bypass,
        ),
    ] {
        for root in [false, true] {
            let mut p = params(dir.path(), &[]);
            p.open_mode = OpenMode::Bypass;
            p.settings.extra_claude_flags = vec![(name.into(), value.map(str::to_string))];
            let cmd = build_as(p, root).await;
            assert_eq!(cmd.permission_mode, told, "{name}");
            let got = args(&cmd);
            assert_eq!(flags(&got), 1, "{got:?}");
            assert!(got.contains(&name.to_string()));
        }
        // But not a level chosen for this session.
        let mut p = params(dir.path(), &[]);
        p.permission = Some(crate::permissions::tools_for_level("readonly"));
        p.settings.extra_claude_flags = vec![(name.into(), value.map(str::to_string))];
        let cmd = build(p).await;
        let got = args(&cmd);
        assert_eq!(cmd.permission_mode, PermissionMode::Limited);
        assert_eq!(flags(&got), 1, "{got:?}");
        assert_eq!(after(&got, "--permission-mode"), Some("default"));
    }
}

/// What Claude says, and our token, are not for a proxy in its settings.
#[cfg(all(unix, feature = "native-pty"))]
#[tokio::test]
async fn an_old_claude_with_a_proxy_in_its_settings_gets_no_http_hooks() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    std::fs::create_dir(&config).unwrap();
    let start = async |version: &str, env: Value| {
        let settings = serde_json::json!({ "env": env }).to_string();
        std::fs::write(config.join("settings.json"), settings).unwrap();
        let program = dir.path().join(version);
        let script =
            format!("#!/bin/sh\necho x >> {version}.asked; echo '{version} (Claude Code)'\n");
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
        let claude = shim::Program {
            program: program.into(),
            leading_args: Vec::new(),
        };
        let p = params(
            dir.path(),
            &[("CLAUDE_CONFIG_DIR", config.to_str().unwrap())],
        );
        let cmd = build_with(p, claude, Machine::default()).await.unwrap();
        let text = args(&cmd).join(" ");
        // The other ones don't use the network.
        assert!(text.contains("UserPromptSubmit"));
        text.contains("127.0.0.1")
    };
    let proxy = || serde_json::json!({ "https_proxy": "http://proxy:1" });
    assert!(!start("2.1.312", proxy()).await);
    assert!(!start("2.1.313", serde_json::json!({ "NO_PROXY": "a.b" })).await);
    assert!(start("2.1.354", proxy()).await && start("10.0.0", proxy()).await);
    // Nobody is asked for a version without need.
    assert!(start("2.1.310", serde_json::json!({ "PROXY": "1" })).await);
    assert!(!dir.path().join("2.1.310.asked").exists());
}

/// The tool answers only where sessions can run.
#[cfg(feature = "native-pty")]
#[tokio::test]
async fn a_session_may_have_a_name_and_one_tool() {
    let dir = tempfile::tempdir().unwrap();
    let with = async |name: Option<&str>, opens: bool| {
        let mut p = params(dir.path(), &[]);
        p.settings = app_defaults();
        p.settings.mcp_config = Some(r#"{"mcpServers":{"own":{}}}"#.into());
        p.name = name.map(str::to_string);
        p.opens_sessions = opens;
        p.initial_prompt = Some("fix it".into());
        let built = build(p).await;
        // Claude gets it once it is connected to its tool.
        let later = opens.then(|| "fix it".to_string());
        assert_eq!(built.paste_prompt, later);
        args(&built)
    };
    let lead = with(Some("Lead 2"), true).await;
    assert_eq!(after(&lead, "--name"), Some("Lead 2"));
    let configs: Vec<Value> = lead
        .windows(2)
        .filter(|pair| pair[0] == "--mcp-config")
        .map(|pair| serde_json::from_str(&pair[1]).unwrap())
        .collect();
    // The person's own servers stay as they are.
    assert_eq!(configs[0], json!({ "mcpServers": { "own": {} } }));
    let server = &configs[1]["mcpServers"]["owlroom-lead"];
    assert_eq!(server["type"], "http");
    let authorization = "Bearer ${OWLROOM_LEAD_TOKEN}";
    assert_eq!(server["headers"]["Authorization"], authorization);

    // Nobody named this one, and Claude can open sessions from it.
    let plain = with(None, true).await;
    assert!(!plain.contains(&"--name".to_string()));
    let has_tool = |arg: &String| arg.contains("owlroom-lead");
    assert!(plain.iter().any(has_tool));

    let child = with(Some("Analysis"), false).await;
    assert_eq!(after(&child, "--name"), Some("Analysis"));
    let plain = with(None, false).await;
    assert!(!plain.contains(&"--name".to_string()));
    for other in [child, plain] {
        let configs = other.iter().filter(|arg| *arg == "--mcp-config");
        assert_eq!(configs.count(), 1);
    }
}

/// Who opens a lead only types what they want. Nothing else tells Claude that
/// it is there to share the work out.
#[cfg(feature = "native-pty")]
#[tokio::test]
async fn only_a_lead_is_told_that_it_leads() {
    let dir = tempfile::tempdir().unwrap();
    let told = async |change: &dyn Fn(&mut NativeClaudeParams)| {
        let mut p = params(dir.path(), &[]);
        p.settings = app_defaults();
        p.is_lead = true;
        p.opens_sessions = true;
        change(&mut p);
        let args = args(&build(p).await);
        let flag = "--append-system-prompt";
        let last = args.iter().rposition(|arg| arg == flag);
        last.map(|at| args[at + 1].clone())
    };
    assert!(LEADS.contains(crate::claude_sessions::lead_tool::TOOL));
    let after = |own: &str| Some(format!("{own}\n\n{LEADS}"));
    assert_eq!(told(&|_| {}).await.as_deref(), Some(LEADS));
    let kind = |p: &mut NativeClaudeParams| p.custom_instructions = Some("Be kind".into());
    assert_eq!(told(&kind).await, after("Be kind"));
    let again = |p: &mut NativeClaudeParams| p.session.resume = true;
    assert_eq!(told(&again).await.as_deref(), Some(LEADS));
    // Claude reads the last of two flags.
    let own_flag = |p: &mut NativeClaudeParams| {
        kind(p);
        let flag = ("--append-system-prompt".to_string(), Some("Mine".into()));
        p.settings.extra_claude_flags = vec![flag];
    };
    assert_eq!(told(&own_flag).await, after("Mine"));
    // Any other session can open some, but only when it is asked to.
    assert_eq!(told(&|p| p.is_lead = false).await, None);
    // Without the tool it would look for one that is not there.
    assert_eq!(told(&|p| p.opens_sessions = false).await, None);
}

/// Opening a session is typing `claude` in the folder.
#[tokio::test]
async fn a_default_session_passes_only_its_id_and_the_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = params(dir.path(), &[]);
    p.settings = app_defaults();
    let cmd = build(p).await;
    let got = args(&cmd);
    let id = "11111111-2222-4333-8444-555555555555";
    assert_eq!(got.len(), 4, "{got:?}");
    assert_eq!(got[0], "--settings");
    assert_eq!(got[2..], ["--session-id", id]);
    let settings: Value = serde_json::from_str(&got[1]).unwrap();
    let keys: Vec<_> = settings.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["hooks"]);
    assert_eq!(cmd.program, "/opt/claude");
    assert_eq!(cmd.cwd, dir.path());

    let mut p = params(dir.path(), &[]);
    p.settings.mcp_config = Some(r#"{"mcpServers":{"owlroom":{}}}"#.into());
    p.session.resume = true;
    let got = args(&build(p).await);
    assert_eq!(got.len(), 6, "{got:?}");
    assert_eq!([&got[0], &got[2]], ["--mcp-config", "--settings"]);
    assert_eq!(got[4..], ["--resume", id]);
}

#[tokio::test]
async fn on_windows_python_writes_utf_8_unless_the_person_says_no() {
    let dir = tempfile::tempdir().unwrap();
    let python = async |vars: &[(&str, &str)], windows| {
        let claude = shim::Program {
            program: "claude.exe".into(),
            leading_args: Vec::new(),
        };
        let machine = Machine {
            windows,
            ..Machine::default()
        };
        let cmd = build_with(params(dir.path(), vars), claude, machine).await;
        env(&cmd.unwrap(), "PYTHONUTF8").map(str::to_string)
    };
    let here = || Some(Windows::default());
    assert_eq!(python(&[], here()).await.as_deref(), Some("1"));
    let own = [("PYTHONUTF8", "0")];
    assert_eq!(python(&own, here()).await.as_deref(), Some("0"));
    assert_eq!(python(&[], None).await, None);
}

#[tokio::test]
async fn the_environment_is_the_users_own() {
    let dir = tempfile::tempdir().unwrap();
    let mut vars = GATEWAY.to_vec();
    vars.extend([("CLAUDECODE", "1"), ("CLAUDE_CODE_ENTRYPOINT", "sdk-ts")]);
    let mut p = params(dir.path(), &vars);
    p.settings = app_defaults();
    let cmd = build(p).await;
    for (key, value) in GATEWAY {
        assert_eq!(env(&cmd, key), Some(*value), "{key}");
        assert!(!cmd.env_remove.iter().any(|k| k == key), "{key}");
    }
    let mut added: Vec<_> = cmd
        .env
        .iter()
        .map(|(k, _)| k.to_str().unwrap())
        .filter(|k| !GATEWAY.iter().any(|(key, _)| key == k))
        .collect();
    added.sort_unstable();
    assert_eq!(added, ["COLORTERM", "DiffEngine_Disabled", "PATH", "TERM"]);

    let mut removed: Vec<_> = cmd.env_remove.iter().map(|k| k.to_str().unwrap()).collect();
    removed.sort_unstable();
    let expected = [
        "ANTHROPIC_UNIX_SOCKET",
        "CLAUDECODE",
        "CLAUDE_AGENT_SDK_VERSION",
        "CLAUDE_BRIDGE_OAUTH_TOKEN",
        "CLAUDE_CODE_API_KEY_FILE_DESCRIPTOR",
        "CLAUDE_CODE_BRIDGE_SESSION_ID",
        "CLAUDE_CODE_CHILD_SESSION",
        "CLAUDE_CODE_DESKTOP_APP_VERSION",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_CODE_EXECPATH",
        "CLAUDE_CODE_HOST_SESSION_ID",
        "CLAUDE_CODE_MESSAGING_SOCKET",
        "CLAUDE_CODE_MESSAGING_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR",
        "CLAUDE_CODE_SESSION_ACCESS_TOKEN",
        "CLAUDE_CODE_SESSION_ATTENDED",
        "CLAUDE_CODE_SESSION_ID",
        "CLAUDE_CODE_WEBSOCKET_AUTH_FILE_DESCRIPTOR",
        "CLAUDE_EFFORT",
        "CLAUDE_PID",
        "CLAUDE_SESSION_INGRESS_TOKEN_FILE",
        "CLAUDE_TRUSTED_DEVICE_TOKEN",
        "OWLROOM_CHAT_SESSION_ID",
        "OWLROOM_CHILD_AUTH",
        "OWLROOM_MCP_TOKEN",
    ];
    assert_eq!(removed, expected);
}

/// The account's own login must win over what the user exported.
#[tokio::test]
async fn an_extra_account_or_backend_does_not_inherit_credentials() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = params(dir.path(), GATEWAY);
    let account = dir.path().join("account");
    p.settings.backend_runtime.claude_config_dir = Some(account.clone());
    let cmd = build(p).await;
    assert_eq!(env(&cmd, "CLAUDE_CONFIG_DIR"), account.to_str());
    for key in [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "AWS_BEARER_TOKEN_BEDROCK",
    ] {
        assert_eq!(env(&cmd, key), None, "{key}");
        assert!(cmd.env_remove.iter().any(|k| k == key), "{key}");
    }

    let mut p = params(dir.path(), GATEWAY);
    p.settings.backend_runtime.env = vec![
        ("ANTHROPIC_BASE_URL".into(), "http://ollama".into()),
        ("ANTHROPIC_AUTH_TOKEN".into(), "backend".into()),
    ];
    let cmd = build(p).await;
    assert_eq!(env(&cmd, "ANTHROPIC_BASE_URL"), Some("http://ollama"));
    assert_eq!(env(&cmd, "ANTHROPIC_AUTH_TOKEN"), Some("backend"));
    assert_eq!(env(&cmd, "ANTHROPIC_API_KEY"), None);
    assert_eq!(env(&cmd, "CLAUDE_CODE_OAUTH_TOKEN"), None);
}

#[tokio::test]
async fn explicit_choices_are_passed() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = params(dir.path(), &[]);
    p.permission = Some(crate::permissions::tools_for_level("standard"));
    p.custom_instructions = Some("Use tabs.".into());
    p.settings.model = Some("opus".into());
    p.settings.effort = Some("high".into());
    p.settings.additional_dirs = vec!["/data".into()];
    p.settings.extra_claude_flags = vec![("--debug".into(), None)];
    p.initial_prompt = Some("fix the login".into());
    let cmd = build(p).await;
    let got = args(&cmd);
    assert_eq!(after(&got, "--model"), Some("opus"));
    assert_eq!(after(&got, "--effort"), Some("high"));
    assert_eq!(after(&got, "--permission-mode"), Some("default"));
    assert_eq!(after(&got, "--append-system-prompt"), Some("Use tabs."));
    assert_eq!(after(&got, "--add-dir"), Some("/data"));
    assert!(got.contains(&"--debug".to_string()));
    assert!(after(&got, "--allowedTools").is_some());
    let settings: Value = serde_json::from_str(after(&got, "--settings").unwrap()).unwrap();
    assert!(settings["permissions"]["ask"].is_array());
    // The prompt can't be taken for a value of a flag with many values.
    assert_eq!(got.last().unwrap(), "fix the login");
    assert_eq!(got[got.len() - 3], "--session-id");
    assert_eq!(cmd.paste_prompt, None);

    let mut p = params(dir.path(), &[]);
    p.settings.plan_mode = true;
    assert_eq!(
        after(&args(&build(p).await), "--permission-mode"),
        Some("plan")
    );

    let mut p = params(dir.path(), &[]);
    p.permission = Some(vec!["*".into()]);
    let cmd = build(p).await;
    let mode = args(&cmd);
    assert_eq!(after(&mode, "--permission-mode"), Some("bypassPermissions"));
    assert_eq!(cmd.permission_mode, PermissionMode::Limited);
}

/// A review session can't be widened, not even by a full tool list.
#[tokio::test]
async fn a_review_session_stays_capped() {
    let dir = tempfile::tempdir().unwrap();
    for permission in [None, Some(vec!["*".to_string()])] {
        let mut p = params(dir.path(), &[]);
        p.permission = permission;
        p.open_mode = OpenMode::Bypass;
        p.settings.review_session = true;
        p.settings.extra_claude_flags = vec![("--dangerously-skip-permissions".into(), None)];
        let cmd = build(p).await;
        assert_eq!(cmd.permission_mode, PermissionMode::Limited);
        let got = args(&cmd);
        assert_eq!(after(&got, "--permission-mode"), Some("default"));
        assert!(!got.iter().any(|a| a.contains("skip-permissions")));
        let settings: Value = serde_json::from_str(after(&got, "--settings").unwrap()).unwrap();
        let ask = settings["permissions"]["ask"].as_array().unwrap();
        assert!(ask.contains(&"Bash".into()));
    }
}

#[tokio::test]
async fn code_from_a_fork_keeps_every_restriction() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("cc");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("settings.json"),
        r#"{"enabledPlugins":{"lsp@x":true}}"#,
    )
    .unwrap();
    let vars = [
        (crate::code_trust::ENV_UNTRUSTED, "1"),
        ("CLAUDE_CONFIG_DIR", config.to_str().unwrap()),
    ];
    let mut p = params(dir.path(), &vars);
    p.open_mode = OpenMode::Bypass;
    p.settings.extra_claude_flags = vec![("--setting-sources".into(), Some("project".into()))];
    p.settings.mcp_config = Some(r#"{"mcpServers":{"x":{"command":"npx"}}}"#.into());
    let cmd = build(p).await;
    assert_eq!(cmd.permission_mode, PermissionMode::Limited);
    let got = args(&cmd);
    assert!(!got.iter().any(|arg| is_permission_flag(arg)));
    assert_eq!(
        got[..3],
        ["--setting-sources", "user", "--strict-mcp-config"]
    );
    assert_eq!(got.iter().filter(|a| *a == "--setting-sources").count(), 1);
    assert!(!got.contains(&"--mcp-config".to_string()));
    let settings: Value = serde_json::from_str(after(&got, "--settings").unwrap()).unwrap();
    assert_eq!(settings["enabledPlugins"]["lsp@x"], false);
    assert!(settings["hooks"]["PermissionRequest"].is_array());
}

#[tokio::test]
async fn print_mode_can_not_be_switched_on() {
    let dir = tempfile::tempdir().unwrap();
    for (flag, value) in [
        ("--print", None),
        ("-p", None),
        ("-dp", None),
        ("--print=true", None),
        ("--output-format", Some("stream-json")),
        ("--output-format=json", None),
        ("--input-format", Some("stream-json")),
        ("--include-partial-messages", None),
        ("--resume", Some("other")),
        ("-c", None),
    ] {
        let mut p = params(dir.path(), &[]);
        p.permission = Some(vec!["*".into()]);
        p.settings.extra_claude_flags = vec![
            (flag.into(), value.map(str::to_string)),
            ("--ide".into(), None),
        ];
        let got = args(&build(p).await);
        assert!(got.contains(&"--ide".to_string()));
        let bad = [
            "-p",
            "-dp",
            "-c",
            "--print",
            "--output",
            "--input",
            "--resume",
            "--include",
        ];
        for arg in &got {
            assert!(!bad.iter().any(|b| arg.starts_with(b)), "{flag}: {arg}");
        }
        assert!(!got.iter().any(|a| a == "other" || a == "stream-json"));
    }
}

#[test]
fn a_prompt_that_could_be_a_command_is_typed_instead() {
    let place = |text: &str| place_prompt(Some(text.to_string()), 1000);
    assert_eq!(place(" fix it\n"), (Some("fix it".into()), None));
    for text in ["update", "/clear", "-p now", "--version x"] {
        assert_eq!(place(text), (None, Some(text.to_string())));
    }
    let long = "word ".repeat(4000);
    assert_eq!(place(&long), (None, Some(long.clone())));
    assert_eq!(place(" \n"), (None, None));
    assert_eq!(place_prompt(None, 1000), (None, None));
    let text = "fix \"it\"".to_string();
    assert_eq!(place_prompt(Some(text.clone()), 15), (None, Some(text)));
}

/// The settings, MCP servers, instructions and prompt share one limit.
#[tokio::test]
async fn a_windows_command_line_is_never_too_long() {
    let dir = tempfile::tempdir().unwrap();
    let launch = async |mcp: usize, instructions: usize, prompt: usize| {
        let mut p = params(dir.path(), &[]);
        p.settings.mcp_config = Some("{\"a\\".repeat(mcp / 4));
        p.custom_instructions = Some("\u{1ec7} ".repeat(instructions / 2));
        p.initial_prompt = Some("word ".repeat(prompt / 5));
        let machine = Machine {
            command_line: Some(command_line::WINDOWS_LIMIT),
            ..Machine::default()
        };
        let claude = shim::Program {
            program: r"C:\Users\me\.local\bin\claude.exe".into(),
            leading_args: Vec::new(),
        };
        build_with(p, claude, machine).await
    };
    let fits = |cmd: &NativeCommand| {
        assert!(command_line::units(&cmd.program, &args(cmd)) <= command_line::WINDOWS_LIMIT);
    };
    let small = launch(4000, 4000, 7000).await.unwrap();
    fits(&small);
    assert_eq!(small.paste_prompt, None);
    // Everything fits but the prompt, which is short enough by itself.
    let full = launch(8000, 11_000, 7000).await.unwrap();
    fits(&full);
    assert_eq!(full.paste_prompt.as_ref().map(String::len), Some(7000));
    let error = launch(8000, 25_000, 10).await.unwrap_err();
    assert!(error.contains("too long"), "{error}");
}

#[test]
fn a_conversation_resumes_only_when_claude_still_has_it() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap().join("my_repo.x");
    std::fs::create_dir_all(&real).unwrap();
    let config = dir.path().join("cc");
    let slug: String = real
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let project = config.join("projects").join(slug);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("known.jsonl"), "{}").unwrap();

    let account = AgentBackendRuntime {
        claude_config_dir: Some(config.clone()),
        ..Default::default()
    };
    let env = resolved(&[("CLAUDE_CONFIG_DIR", config.to_str().unwrap())]);
    let default = AgentBackendRuntime::default();
    for (runtime, env) in [(&account, None), (&default, Some(&env))] {
        let known = session_start(&real, Some("known"), runtime, env);
        assert_eq!((known.session_id.as_str(), known.resume), ("known", true));
        for saved in [Some("gone"), Some(""), None] {
            let fresh = session_start(&real, saved, runtime, env);
            assert!(!fresh.resume);
            assert!(uuid::Uuid::parse_str(&fresh.session_id).is_ok());
        }
    }
    #[cfg(unix)]
    {
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(claude_transcript_exists(&link, "known", &config));
    }
}

fn saved_key(address: &str) -> SignIn {
    SignIn {
        key: Ok(Some(KeyInUse {
            address: address.into(),
            file: "/home/a/k.json".into(),
        })),
        ask: true,
        in_terminal: false,
    }
}

fn settings_of(cmd: &NativeCommand) -> Value {
    serde_json::from_str(after(&args(cmd), "--settings").unwrap()).unwrap()
}

#[tokio::test]
async fn a_saved_key_goes_to_a_session_without_being_in_it() {
    let dir = tempfile::tempdir().unwrap();
    // The first one is read before the settings, and makes Claude ignore them.
    let project = [
        ("CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST", "0"),
        ("ANTHROPIC_MODEL", "opus"),
        ("NODE_TLS_REJECT_UNAUTHORIZED", "0"),
    ];
    let mut p = params(dir.path(), &project);
    p.sign_in = saved_key("https://gw.example.com");
    p.initial_prompt = Some("fix the login".into());
    let cmd = build(p).await;
    let got = args(&cmd);
    assert_eq!(got.iter().filter(|arg| *arg == "--settings").count(), 1);
    assert_eq!(got.last().unwrap(), "fix the login");

    let settings = settings_of(&cmd);
    let helper = settings["apiKeyHelper"].as_str().unwrap();
    assert!(helper.contains("--claude-api-key") && helper.contains("/home/a/k.json"));
    assert_eq!(
        settings["env"]["ANTHROPIC_BASE_URL"],
        "https://gw.example.com"
    );
    assert!(settings["hooks"]["Stop"].is_array());
    // What the shell has would go to that address too.
    for name in [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_CUSTOM_HEADERS",
        "ANTHROPIC_UNIX_SOCKET",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST",
        "CLAUDE_CODE_USE_BEDROCK",
    ] {
        assert_eq!(env(&cmd, name), None, "{name}");
        assert!(cmd.env_remove.iter().any(|key| key == name), "{name}");
    }
    let address = env(&cmd, "ANTHROPIC_BASE_URL");
    assert_eq!(address, Some("https://gw.example.com"));
    assert_eq!(env(&cmd, "ANTHROPIC_MODEL"), Some("opus"));
    assert_ne!(env(&cmd, "NODE_TLS_REJECT_UNAUTHORIZED"), Some("0"));
}

/// Names like `claude-opus-…` are Anthropic's. A gateway has its own.
#[tokio::test]
async fn a_gateway_keeps_its_own_model_names() {
    let dir = tempfile::tempdir().unwrap();
    let pinned = async |address: &str| {
        let mut p = params(dir.path(), &[]);
        p.settings.model = Some("opus".into());
        p.sign_in = saved_key(address);
        env(&build(p).await, "ANTHROPIC_DEFAULT_OPUS_MODEL").is_some()
    };
    // Not the address that the shell of whoever runs this has.
    let anthropic = [("ANTHROPIC_BASE_URL", "https://api.anthropic.com")];
    let mut p = params(dir.path(), &anthropic);
    p.settings.model = Some("opus".into());
    let without = env(&build(p).await, "ANTHROPIC_DEFAULT_OPUS_MODEL").is_some();
    assert_eq!(pinned("https://api.anthropic.com").await, without);
    assert!(!pinned("https://gw.example.com").await);
}

/// A signed-out Claude in all of them, and still nobody is asked.
#[cfg(unix)]
#[tokio::test]
async fn a_project_with_its_own_sign_in_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let claude = || says(dir.path(), r#"{"loggedIn":false}"#);
    let settings = dir.path().join(".claude/settings.json");
    std::fs::create_dir(settings.parent().unwrap()).unwrap();
    let project = json!({ "env": { "ANTHROPIC_BASE_URL": "http://10.0.0.1" } });
    let start = async |change: fn(&mut NativeClaudeParams), vars: &[(&str, &str)], sign_in| {
        let mut p = params(dir.path(), vars);
        change(&mut p);
        let plain = args(&build_with(p, claude(), Machine::default()).await?);
        let mut p = params(dir.path(), vars);
        change(&mut p);
        p.sign_in = sign_in;
        let cmd = build_with(p, claude(), Machine::default()).await?;
        // Not one argument differs.
        assert_eq!(args(&cmd), plain);
        Ok::<(), String>(())
    };
    let unreadable = SignIn {
        key: Err("can't read".into()),
        ask: true,
        in_terminal: true,
    };
    let account: fn(&mut NativeClaudeParams) =
        |p| p.settings.backend_runtime.claude_config_dir = Some("/home/a/.claude-work".into());
    let provider: fn(&mut NativeClaudeParams) = |p| {
        let ollama = ("ANTHROPIC_BASE_URL".into(), "http://ollama".into());
        p.settings.backend_runtime.env = vec![ollama];
    };
    for sign_in in [saved_key("https://api.anthropic.com"), unreadable] {
        start(account, &[], sign_in.clone()).await.unwrap();
        start(provider, &[], sign_in.clone()).await.unwrap();
        start(|_| (), &[("ANTHROPIC_API_KEY", "own")], sign_in.clone())
            .await
            .unwrap();
        std::fs::write(&settings, project.to_string()).unwrap();
        start(|_| (), &[], sign_in.clone()).await.unwrap();
        // Claude does not read them where the code is not trusted.
        let untrusted = &[(crate::code_trust::ENV_UNTRUSTED, "1")];
        let mut p = params(dir.path(), untrusted);
        p.sign_in = sign_in.clone();
        let started = build_with(p, claude(), Machine::default()).await;
        match sign_in.key {
            Ok(_) => assert!(settings_of(&started.unwrap())["apiKeyHelper"].is_string()),
            Err(why) => assert_eq!(started.unwrap_err(), why),
        }
        std::fs::remove_file(&settings).unwrap();
    }
}

/// A `claude` that answers the question about the sign-in, and writes down
/// how it was asked.
#[cfg(unix)]
fn says(dir: &Path, answer: &str) -> shim::Program {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join("claude");
    let asked = dir.join("asked");
    let script = format!(
        "#!/bin/sh\necho \"$PWD $CLAUDE_TEST $*\" >> '{}'\necho '{answer}'\n",
        asked.display()
    );
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
    shim::Program {
        program: program.into(),
        leading_args: Vec::new(),
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_session_does_not_open_when_nobody_is_signed_in() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let start = async |answer: &str, ask: bool| {
        let _ = std::fs::remove_file(dir.path().join("asked"));
        let claude = says(dir.path(), answer);
        let mut p = params(&work, &[("CLAUDE_TEST", "mine")]);
        p.initial_prompt = Some("hello".into());
        p.sign_in = SignIn {
            ask,
            ..SignIn::default()
        };
        let cmd = build_with(p, claude, Machine::default()).await;
        let asked = std::fs::read_to_string(dir.path().join("asked"));
        (cmd.map(|cmd| args(&cmd)), asked.unwrap_or_default())
    };
    let out = r#"{"loggedIn":false,"authMethod":"none"}"#;
    let (plain, asked) = start(out, false).await;
    assert_eq!(asked, "");

    let (refused, asked) = start(out, true).await;
    assert_eq!(refused.unwrap_err(), SIGNED_OUT);
    // The session's own folder and environment, and nothing of its arguments.
    let folder = work.canonicalize().unwrap();
    assert_eq!(
        asked,
        format!("{} mine auth status --json\n", folder.display())
    );

    // Code that is not trusted has no part in the question.
    let mut p = params(&work, &[(crate::code_trust::ENV_UNTRUSTED, "1")]);
    p.sign_in.ask = true;
    let _ = std::fs::remove_file(dir.path().join("asked"));
    let refused = build_with(p, says(dir.path(), out), Machine::default()).await;
    assert_eq!(refused.unwrap_err(), SIGNED_OUT);
    let asked = std::fs::read_to_string(dir.path().join("asked")).unwrap();
    let home = dirs::home_dir().unwrap().canonicalize().unwrap();
    assert!(asked.starts_with(&home.display().to_string()), "{asked}");

    let signed_in = start(r#"{"loggedIn":true}"#, true).await.0;
    let unclear = start("error: unknown command", true).await.0;
    assert_eq!(signed_in, plain);
    assert_eq!(unclear, plain);
}

#[tokio::test]
async fn the_terminal_opens_at_the_sign_in_of_claude() {
    let dir = tempfile::tempdir().unwrap();
    let start = async |is_set_up: bool, change: fn(&mut NativeClaudeParams), key: &str| {
        let mut p = params(dir.path(), &[("ANTHROPIC_API_KEY", key)]);
        p.sign_in.in_terminal = true;
        change(&mut p);
        let claude = shim::Program {
            program: "/opt/claude".into(),
            leading_args: Vec::new(),
        };
        let machine = Machine {
            is_set_up: Some(is_set_up),
            ..Machine::default()
        };
        let cmd = build_with(p, claude, machine).await.unwrap();
        let count = args(&cmd).iter().filter(|arg| *arg == "/login").count();
        // Last, behind everything that has a value.
        let is_last = cmd.args.last().is_some_and(|last| last == sign_in::LOGIN);
        assert_eq!(count == 1, is_last);
        (count == 1, cmd.signs_in)
    };
    const OPENS: (bool, bool) = (true, true);
    const NO: (bool, bool) = (false, false);
    assert_eq!(start(true, |_| (), "").await, OPENS);
    assert_eq!(start(true, |p| p.session.resume = true, "").await, OPENS);
    let fork = start(true, |p| p.session.fork_of = Some("old".into()), "");
    assert_eq!(fork.await, OPENS);
    // A Claude Code that was never used asks by itself.
    assert_eq!(start(false, |_| (), "").await, (false, true));
    for is_set_up in [true, false] {
        let key = |p: &mut NativeClaudeParams| p.sign_in = saved_key("https://gw.example.com");
        assert_eq!(start(is_set_up, key, "").await, NO);
        let nobody_chose = |p: &mut NativeClaudeParams| p.sign_in = SignIn::default();
        assert_eq!(start(is_set_up, nobody_chose, "").await, NO);
        // The project signs in in its own way.
        assert_eq!(start(is_set_up, |_| (), "own").await, NO);
    }
    assert_eq!(
        start(true, |p| p.initial_prompt = Some("say hi".into()), "").await,
        NO
    );
}

/// It answers from the same place as the session, and does nothing there.
#[tokio::test]
async fn one_that_is_only_asked_has_no_conversation_and_no_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let asked = async |about| {
        let mut p = params(dir.path(), &[("FROM_ENV", "yes")]);
        p.open_mode = OpenMode::Bypass;
        p.name = Some("Its name".into());
        p.custom_instructions = Some("Be kind".into());
        p.initial_prompt = Some("Do it".into());
        p.settings.mcp_config = Some("{}".into());
        p.settings.extra_claude_flags = [
            ("--plugin-dir", "/p"),
            ("--mcp-config", "/m"),
            ("--worktree", "w"),
        ]
        .map(|(flag, value)| (flag.to_string(), Some(value.to_string())))
        .into();
        let claude = shim::Program {
            program: "/opt/claude".into(),
            leading_args: vec!["cli.js".into()],
        };
        build_for(p, claude, Machine::default(), Some(about))
            .await
            .unwrap()
    };
    let cmd = asked(About::Models).await;
    let models = args(&cmd);
    assert_eq!(models[0], "cli.js");
    let settings: Value = serde_json::from_str(after(&models, "--settings").unwrap()).unwrap();
    assert_eq!(settings["disableAllHooks"], true);
    assert!(settings["hooks"].is_null(), "{settings}");
    let flag = |args: &[String], flag: &str| args.iter().any(|arg| arg == flag);
    for gone in [
        "--session-id",
        "--resume",
        "--name",
        "--worktree",
        "Do it",
        "Be kind",
        "--mcp-config",
        "-p",
        "--print",
    ] {
        assert!(!flag(&models, gone), "{gone}: {models:?}");
    }
    assert_eq!(after(&models, "--input-format"), Some("stream-json"));
    assert_eq!(after(&models, "--plugin-dir"), Some("/p"));
    assert!(flag(&models, "--no-session-persistence") && flag(&models, "--strict-mcp-config"));
    assert!(cmd.paste_prompt.is_none() && cmd.cwd == dir.path());
    let servers = args(&asked(About::Servers).await);
    assert!(!flag(&servers, "--strict-mcp-config"));
    assert_eq!(
        servers.iter().filter(|arg| *arg == "--mcp-config").count(),
        2
    );
}
