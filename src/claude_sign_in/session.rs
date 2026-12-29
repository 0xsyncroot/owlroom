//! What a sign-in means for one session that is about to start.
//!
//! What belongs to a project is more specific and stays: its Claude account,
//! another provider, its environment, its `.claude/settings*.json`. For the
//! machine as a whole the saved key wins over everything else, so that
//! choosing it has an effect.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::process::Command;

use super::{SIGNED_OUT, Store, address, helper, route};
use crate::agent::environment::build_agent_command;
use crate::agent::model_aliases::settings_files;
use crate::agent_backend::AgentBackendRuntime;
use crate::claude_sessions::launch::claude_config_dir;
use crate::env_provider::ResolvedEnv;
use crate::model::CodeTrust;

pub(super) const BASE_URL: &str = "ANTHROPIC_BASE_URL";
const CONFIG_DIR: &str = crate::claude_accounts::CLAUDE_CONFIG_DIR_ENV;
const PROVIDER: &str = "CLAUDE_CODE_USE_";
const HEADERS: &str = "ANTHROPIC_CUSTOM_HEADERS";
const GATEWAY: &str = "CLAUDE_CODE_USE_GATEWAY";
const SOCKET: &str = "ANTHROPIC_UNIX_SOCKET";
/// With it the CLI takes neither a helper nor an address from its settings.
const MANAGED_BY_HOST: &str = "CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST";

/// Every variable that decides who `claude` talks to and as whom. Whoever
/// sets one of them has chosen how to sign in.
const CHOOSES: &[&str] = &[
    BASE_URL,
    CONFIG_DIR,
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    HEADERS,
    SOCKET,
    "CLAUDE_CODE_OAUTH_TOKEN",
    MANAGED_BY_HOST,
    "CLAUDE_CODE_USE_ANTHROPIC_AWS",
    "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_FOUNDRY",
    GATEWAY,
    "CLAUDE_CODE_USE_MANTLE",
    "CLAUDE_CODE_USE_VERTEX",
];

/// Ways to get in that `claude auth status` does not count: it says that
/// nobody is signed in, and a session works all the same.
const UNCOUNTED: [&str; 3] = [HEADERS, SOCKET, GATEWAY];

/// Models by the names that one provider has for them.
const MODELS: &[&str] = &[
    "ANTHROPIC_MODEL",
    "ANTHROPIC_SMALL_FAST_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL",
];

/// The CLI answers in a tenth of a second. In a nix shell and on a busy
/// computer it takes longer, and without an answer a session opens that nobody
/// is signed in for.
const ANSWER_WAIT: Duration = Duration::from_secs(10);

/// How a session of this machine signs in, unless its project says more.
#[derive(Debug, Clone)]
pub struct SignIn {
    /// The key it uses, or why the saved one can't be read.
    pub key: Result<Option<KeyInUse>, String>,
    /// Without a key: do not start when Claude Code says that nobody is
    /// signed in.
    pub ask: bool,
    /// The person wants to sign in in Claude's terminal: open that there.
    pub in_terminal: bool,
}

/// No saved key, no question.
impl Default for SignIn {
    fn default() -> Self {
        Self {
            key: Ok(None),
            ask: false,
            in_terminal: false,
        }
    }
}

/// Where the saved key goes and where it is. The key itself is not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInUse {
    pub address: String,
    pub file: PathBuf,
}

impl KeyInUse {
    pub(crate) fn is_anthropic(&self) -> bool {
        self.address == address::ANTHROPIC
    }
}

impl SignIn {
    /// What is chosen on this machine.
    pub fn here(ask: bool) -> Self {
        Self::from(&Store::here(), ask)
    }

    pub fn from(store: &Store, ask: bool) -> Self {
        let key = store.load().map(|kept| {
            let kept = kept.filter(|kept| kept.in_use)?;
            Some(KeyInUse {
                address: kept.address().to_string(),
                file: store.path.clone(),
            })
        });
        Self {
            key,
            ask,
            in_terminal: false,
        }
    }
}

/// Whether the variable is there and says yes, for one that is a switch.
fn is_set(name: &str, value: &str) -> bool {
    let value = value.trim();
    let off = value == "0" || value.eq_ignore_ascii_case("false");
    let is_switch = name.starts_with(PROVIDER) || name == MANAGED_BY_HOST;
    !(value.is_empty() || off && is_switch)
}

/// Whether these Claude settings choose how to sign in.
fn chooses(settings: &Value) -> bool {
    let helper = settings["apiKeyHelper"].as_str();
    helper.is_some_and(|helper| !helper.trim().is_empty())
        || CHOOSES.iter().any(|name| {
            let mut values = variables(settings, name).into_iter();
            values.any(|value| is_set(name, &value))
        })
}

/// In any letter case: on Windows they are one variable. The name as it is
/// goes first.
pub(super) fn variables(settings: &Value, name: &str) -> Vec<String> {
    let env = settings["env"].as_object().into_iter().flatten();
    let mut all: Vec<_> = env
        .filter(|(key, _)| key.eq_ignore_ascii_case(name))
        .collect();
    all.sort_by_key(|(key, _)| *key != name);
    let texts = all.into_iter().filter_map(|(_, value)| match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    });
    texts.collect()
}

/// `None` for a file that is not there or makes no sense, as for Claude.
pub(super) fn read(file: &Path) -> Option<Value> {
    let text = std::fs::read(file).ok()?;
    // Some editors on Windows put a mark at the start.
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text);
    serde_json::from_slice(text).ok()
}

/// Whether the project says itself how its sessions sign in. Ours stays out
/// of it then, and so does the question.
///
/// The settings that an organization manages count too: they win over
/// everything we pass, so our key could go to their address.
pub(crate) fn project_chooses(
    runtime: &AgentBackendRuntime,
    env: &ResolvedEnv,
    dir: &Path,
    trust: CodeTrust,
) -> bool {
    if runtime.claude_config_dir.is_some() || !runtime.env.is_empty() {
        return true;
    }
    let shell = crate::env::enriched_env();
    let is_of_the_shell = |name: &str, value: &str| {
        let shell = shell.vars.get(name).and_then(Option::as_deref);
        shell == Some(value) || std::env::var(name).is_ok_and(|own| own == value)
    };
    environment_chooses(env, is_of_the_shell) || files_choose(&project_files(dir, trust))
}

/// Of the organization and of the project. Claude does not read the settings
/// of code that is not trusted.
pub(crate) fn project_files(dir: &Path, trust: CodeTrust) -> Vec<PathBuf> {
    settings_files(None, trust.is_trusted().then_some(dir))
}

fn files_choose(files: &[PathBuf]) -> bool {
    let mut settings = files.iter().filter_map(|file| read(file));
    settings.any(|settings| chooses(&settings))
}

/// Whether the environment of a project chooses, apart from what it has from
/// the person's shell.
fn environment_chooses(env: &ResolvedEnv, is_of_the_shell: impl Fn(&str, &str) -> bool) -> bool {
    env.vars.iter().any(|(own, value)| {
        let mut chooses = CHOOSES.iter().filter(|name| name.eq_ignore_ascii_case(own));
        let (Some(name), Some(value)) = (chooses.next(), value) else {
            return false;
        };
        is_set(name, value) && !is_of_the_shell(own, value)
    })
}

/// Put the way to the key into the `--settings` in `args`, over whatever else
/// chooses a sign-in in the shell and in the person's own settings.
pub(crate) fn add_key(
    mut args: Vec<String>,
    key: &KeyInUse,
    config_dir: Option<&Path>,
    project: &[PathBuf],
    env: &ResolvedEnv,
) -> Result<Vec<String>, String> {
    // The last one wins in Claude Code. It is ours: nobody can set the flag.
    let at = args.iter().rposition(|arg| arg == "--settings");
    let mut settings = match at {
        Some(at) => (args.get(at + 1))
            .and_then(|text| serde_json::from_str(text).ok())
            .filter(Value::is_object)
            .ok_or("Could not read the settings of this Claude launch")?,
        None => json!({}),
    };
    settings["apiKeyHelper"] = helper::command(&address::mark(&key.address), &key.file)?.into();
    if !settings["env"].is_object() {
        settings["env"] = json!({});
    }
    let own = config_dir.and_then(|dir| read(&dir.join("settings.json")));
    let clears_models = names_another_place(&key.address, own.as_ref(), env);
    let cleared = CHOOSES.iter().filter(|name| **name != CONFIG_DIR);
    let models = MODELS.iter().filter(|_| clears_models);
    for name in cleared.chain(models) {
        settings["env"][*name] = "".into();
    }
    settings["env"][BASE_URL] = key.address.as_str().into();
    for (name, value) in route::own_variables(&key.address, project, own.as_ref()) {
        settings["env"][name] = value.into();
    }

    let settings = settings.to_string();
    match at {
        Some(at) => args[at + 1] = settings,
        None => args.extend(["--settings".to_string(), settings]),
    }
    Ok(args)
}

/// Take what else chooses a sign-in out of the environment. The CLI reads some
/// of it before its settings, and one switch makes it ignore them. `env` is
/// what the project has set on `cmd`.
pub(crate) fn only_this_key(cmd: &mut Command, key: &KeyInUse, env: &ResolvedEnv) {
    for name in CHOOSES.iter().filter(|name| **name != CONFIG_DIR) {
        cmd.env_remove(name);
    }
    cmd.env(BASE_URL, &key.address);
    route::keep_own(cmd, &key.address, env);
}

/// What the shell and the person's own settings say for a variable.
fn values(name: &str, settings: Option<&Value>, env: &ResolvedEnv) -> Vec<String> {
    let in_env = match env.vars.get(name) {
        Some(value) => value.clone(),
        None => std::env::var(name).ok(),
    };
    let in_settings = settings.map(|settings| variables(settings, name));
    let values = in_env.into_iter().chain(in_settings.into_iter().flatten());
    values.filter(|value| is_set(name, value)).collect()
}

/// Whether Claude Code can tell if somebody is signed in, see [`UNCOUNTED`].
pub(crate) fn can_tell(config_dir: Option<&Path>, env: &ResolvedEnv) -> bool {
    let own = config_dir.and_then(|dir| read(&dir.join("settings.json")));
    let mut uncounted = UNCOUNTED.iter();
    uncounted.all(|name| values(name, own.as_ref(), env).is_empty())
}

/// Opens Claude Code's own sign-in, given as its first message.
pub(crate) const LOGIN: &str = "/login";

/// Whether Claude Code was used here before. The first time it asks for a
/// sign-in by itself, and would ask twice.
pub(crate) fn is_set_up(config_dir: Option<&Path>) -> bool {
    is_set_up_in(config_dir, dirs::home_dir().as_deref())
}

/// Its state is in the folder that a person chose, or in the home folder
/// beside its own one.
fn is_set_up_in(config_dir: Option<&Path>, home: Option<&Path>) -> bool {
    let home = home.filter(|home| config_dir.is_none_or(|dir| dir == home.join(".claude")));
    let mut states = config_dir
        .into_iter()
        .chain(home)
        .filter_map(|dir| read(&dir.join(".claude.json")));
    states.any(|state| state["hasCompletedOnboarding"] == true)
}

/// Whether the shell or the person's settings send Claude to another provider
/// or address. Model names there are that one's.
fn names_another_place(address: &str, settings: Option<&Value>, env: &ResolvedEnv) -> bool {
    let values = |name: &str| values(name, settings, env);
    let mut providers = CHOOSES.iter().filter(|name| name.starts_with(PROVIDER));
    let is_other = |url: &String| !address::is_at(url, address);
    providers.any(|name| !values(name).is_empty()) || values(BASE_URL).iter().any(is_other)
}

/// Ask Claude Code itself. `None` when it does not say.
pub(crate) async fn is_signed_in(status: Command) -> Option<bool> {
    answer_within(ANSWER_WAIT, status).await
}

async fn answer_within(wait: Duration, mut status: Command) -> Option<bool> {
    status
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(wait, status.output()).await;
    if output.is_err() {
        tracing::warn!(target: "owlroom::agent", "Claude Code did not say in time who is signed in");
    }
    let output = output.ok()?.ok()?;
    // It ends with an error when nobody is signed in, and says so as well.
    let text = String::from_utf8_lossy(&output.stdout);
    let answer: Value = serde_json::from_str(text.get(text.find('{')?..)?.trim()).ok()?;
    answer["loggedIn"].as_bool()
}

/// The arguments of that question.
pub(crate) fn status_args(leading: &[String]) -> Vec<String> {
    let ask = ["auth", "status", "--json"].map(str::to_string);
    leading.iter().cloned().chain(ask).collect()
}

/// Fails when Claude Code says clearly that nobody is signed in.
pub(crate) async fn check(status: Command) -> Result<(), String> {
    match is_signed_in(status).await {
        Some(false) => Err(SIGNED_OUT.to_string()),
        Some(true) | None => Ok(()),
    }
}

/// Whether sessions of this machine find somebody signed in, where neither a
/// project nor a saved key says more. `None` when Claude Code does not say.
pub async fn is_signed_in_here() -> Option<bool> {
    let claude = crate::agent::resolve_claude_path().await;
    let home = dirs::home_dir()?;
    crate::env::wait_for_shell_env_probe().await;
    let env = crate::env::enriched_env();
    let config_dir = claude_config_dir(&AgentBackendRuntime::default(), Some(&env));
    let args = status_args(&[]);
    let built = build_agent_command(&claude, &args, &home, Some(&env)).await;
    let mut status = built.command;
    crate::process::remove_claude_session_stamps(&mut status);
    crate::agent::usage_data::apply(&mut status);
    let signed_in = is_signed_in(status).await;
    // Its no may be wrong then, its yes is not.
    signed_in.filter(|yes| *yes || can_tell(config_dir.as_deref(), &env))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(vars: &[(&str, &str)]) -> ResolvedEnv {
        let vars = vars.iter();
        ResolvedEnv {
            vars: vars
                .map(|(name, value)| (name.to_string(), Some(value.to_string())))
                .collect(),
            sources: Vec::new(),
        }
    }

    fn key(address: &str) -> KeyInUse {
        KeyInUse {
            address: address.into(),
            file: "/home/a/k.json".into(),
        }
    }

    #[test]
    fn claude_was_used_before_once_it_has_said_hello() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let (usual, chosen) = (home.join(".claude"), home.join("work"));
        std::fs::create_dir(&chosen).unwrap();
        let is = |dir: &Path| is_set_up_in(Some(dir), Some(home));
        assert!(!is(&usual));
        for (text, expected) in [
            (r#"{"hasCompletedOnboarding":true}"#, true),
            (r#"{"numStartups":1}"#, false),
            ("{", false),
        ] {
            std::fs::write(home.join(".claude.json"), text).unwrap();
            assert_eq!(is(&usual), expected, "{text}");
            assert_eq!(is_set_up_in(None, Some(home)), expected, "{text}");
            // One folder says nothing about another.
            assert!(!is(&chosen));
        }
        let state = r#"{"hasCompletedOnboarding":true}"#;
        std::fs::write(chosen.join(".claude.json"), state).unwrap();
        assert!(is(&chosen));
        assert!(!is(&usual));
    }

    #[test]
    fn a_variable_of_the_project_chooses_and_one_of_the_shell_does_not() {
        let shell = |name: &str, value: &str| {
            (name, value) == ("ANTHROPIC_API_KEY", "of-the-shell")
                || (name, value) == ("CLAUDE_CONFIG_DIR", "/home/a/.claude-work")
        };
        let chooses = |vars: &[(&str, &str)]| environment_chooses(&resolved(vars), shell);
        assert!(!chooses(&[]));
        assert!(!chooses(&[
            ("ANTHROPIC_API_KEY", "of-the-shell"),
            ("CLAUDE_CONFIG_DIR", "/home/a/.claude-work"),
        ]));
        assert!(chooses(&[("ANTHROPIC_API_KEY", "of-the-project")]));
        assert!(chooses(&[("CLAUDE_CONFIG_DIR", "/work/x/.claude")]));
        assert!(chooses(&[("CLAUDE_CODE_USE_VERTEX", "1")]));
        // One variable on Windows, whatever its letters.
        assert!(chooses(&[("anthropic_base_url", "http://10.0.0.1")]));
        assert!(chooses(&[("Claude_Code_Use_Bedrock", "1")]));
        assert!(!chooses(&[
            ("CLAUDE_CODE_USE_VERTEX", "0"),
            ("CLAUDE_CODE_USE_BEDROCK", "false"),
            ("ANTHROPIC_BASE_URL", " "),
            ("ANTHROPIC_MODEL", "opus"),
        ]));
    }

    #[test]
    fn settings_choose_with_a_helper_or_a_variable() {
        for settings in [
            json!({ "apiKeyHelper": "print-key" }),
            json!({ "env": { "ANTHROPIC_AUTH_TOKEN": "x" } }),
            json!({ "env": { "CLAUDE_CODE_USE_BEDROCK": 1 } }),
            json!({ "env": { "anthropic_base_url": "http://10.0.0.1" } }),
            json!({ "env": { "ANTHROPIC_BASE_URL": "", "anthropic_base_url": "http://10.0.0.1" } }),
            json!({ "env": { "CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST": "1" } }),
        ] {
            assert!(chooses(&settings), "{settings}");
        }
        for settings in [
            json!({}),
            json!([]),
            json!({ "apiKeyHelper": "", "env": { "ANTHROPIC_API_KEY": "" } }),
            json!({ "env": { "CLAUDE_CODE_USE_BEDROCK": false, "FOO": "x" }, "model": "opus" }),
        ] {
            assert!(!chooses(&settings), "{settings}");
        }
    }

    /// The first one is the organization's, on every platform.
    #[test]
    fn one_file_of_all_is_enough() {
        let dir = tempfile::tempdir().unwrap();
        let mut files = settings_files(None, Some(dir.path()));
        assert!(files[0].ends_with("managed-settings.json"));
        files.truncate(1);
        files[0] = dir.path().join("managed-settings.json");
        assert!(!files_choose(&files));
        let gateway = r#"{"env":{"ANTHROPIC_BASE_URL":"https://gw.example.com"}}"#;
        std::fs::write(&files[0], gateway).unwrap();
        assert!(files_choose(&files));
        std::fs::write(&files[0], "{ damaged").unwrap();
        assert!(!files_choose(&files));
    }

    fn with_key(args: &[&str], env: &[(&str, &str)], own: Value) -> Result<Value, String> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), own.to_string()).unwrap();
        let args = args.iter().map(|arg| arg.to_string()).collect();
        let key = key("https://gw.example.com");
        let args = add_key(args, &key, Some(dir.path()), &[], &resolved(env))?;
        assert_eq!(args[args.len() - 2], "--settings");
        Ok(serde_json::from_str(args.last().unwrap()).unwrap())
    }

    #[test]
    fn the_key_wins_over_the_shell_and_the_persons_settings() {
        let elsewhere = &[("ANTHROPIC_BASE_URL", "")];
        let added = with_key(&["--debug"], elsewhere, json!({})).unwrap();
        let helper = added["apiKeyHelper"].as_str().unwrap();
        assert!(helper.contains(helper::FLAG) && helper.contains("/home/a/k.json"));
        let env = added["env"].as_object().unwrap();
        assert_eq!(env["ANTHROPIC_BASE_URL"], "https://gw.example.com");
        let empty = |name: &str| env.get(name).is_some_and(|value| value == "");
        for name in CHOOSES {
            assert_eq!(
                empty(name),
                ![BASE_URL, CONFIG_DIR].contains(name),
                "{name}"
            );
        }
        assert!(!MODELS.iter().any(|name| env.contains_key(*name)));
    }

    #[test]
    fn what_the_app_itself_sets_stays() {
        let ours = r#"{"fastMode":true,"env":{"FOO":"1"},"permissions":{"ask":["Bash"]}}"#;
        let added = with_key(&["--settings", ours], &[], json!({})).unwrap();
        assert_eq!(added["fastMode"], true);
        assert_eq!(added["env"]["FOO"], "1");
        assert_eq!(added["permissions"]["ask"][0], "Bash");
        for broken in ["/home/a/settings.json", "[]", ""] {
            assert!(with_key(&["--settings", broken], &[], json!({})).is_err());
        }
    }

    /// Claude Code says that nobody is signed in, though it can work.
    #[test]
    fn some_ways_to_sign_in_are_not_known_to_claude_code() {
        let dir = tempfile::tempdir().unwrap();
        let tells = |vars: &[(&str, &str)]| can_tell(Some(dir.path()), &resolved(vars));
        // An empty one takes the place of what this test inherits.
        let none = UNCOUNTED.map(|name| (name, ""));
        assert!(tells(&none));
        assert!(!tells(&[none[0], none[1], (GATEWAY, "1")]));
        assert!(!tells(&[(HEADERS, "x-api-key: a"), none[1], none[2]]));
        let own = json!({ "env": { "ANTHROPIC_UNIX_SOCKET": "/run/claude.sock" } });
        std::fs::write(dir.path().join("settings.json"), own.to_string()).unwrap();
        assert!(!tells(&none));
    }

    /// The other place would not be asked, only its model names would stay.
    #[test]
    fn model_names_of_another_place_are_cleared() {
        let cleared = |env: &[(&str, &str)], own: Value| {
            let added = with_key(&[], env, own).unwrap();
            MODELS.iter().all(|name| added["env"][*name] == "")
        };
        let bedrock = json!({ "env": { "CLAUDE_CODE_USE_BEDROCK": "1" } });
        assert!(cleared(&[("CLAUDE_CODE_USE_BEDROCK", "1")], json!({})));
        assert!(cleared(&[], bedrock));
        assert!(cleared(
            &[("ANTHROPIC_BASE_URL", "http://10.0.0.1:4000")],
            json!({})
        ));
        // The same gateway, written in another way.
        assert!(!cleared(
            &[("ANTHROPIC_BASE_URL", "https://gw.example.com/v1/")],
            json!({})
        ));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn only_a_clear_answer_counts() {
        let said = async |script: &str| {
            let mut sh = crate::process::command("/bin/sh");
            sh.args(["-c", script]);
            is_signed_in(sh).await
        };
        let out = r#"echo '{"loggedIn": false, "authMethod": "none"}'; exit 1"#;
        assert_eq!(said(out).await, Some(false));
        assert_eq!(said(r#"echo '{"loggedIn": true}'"#).await, Some(true));
        // A nix shell can greet first.
        assert_eq!(
            said(r#"echo hi; echo '{"loggedIn": true}'"#).await,
            Some(true)
        );
        for unclear in [
            "echo \"error: unknown command 'auth'\" >&2; exit 1",
            "echo 'Not signed in'",
            "echo '{}'",
            "exit 0",
        ] {
            assert_eq!(said(unclear).await, None, "{unclear}");
        }
        let missing = crate::process::command("/nowhere/claude");
        assert_eq!(is_signed_in(missing).await, None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_answer_that_never_comes_does_not_hold_the_session() {
        let mut sleeps = crate::process::command("/bin/sh");
        sleeps.args(["-c", "sleep 30"]);
        let begin = std::time::Instant::now();
        let answer = answer_within(Duration::from_millis(50), sleeps).await;
        assert_eq!(answer, None);
        assert!(begin.elapsed() < Duration::from_secs(5));
    }
}
