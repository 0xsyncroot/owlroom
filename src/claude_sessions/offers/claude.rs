//! Asks Claude Code. It runs as programs drive it, over its input and output,
//! and is asked about itself instead of being given a prompt.

use std::collections::HashMap;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use super::{
    ModelChoice, ModelOffer, ModelOffers, ServerKind, ServerScope, ServerSeen, ServerState,
    program_name, site,
};

/// It answers within two seconds, and much later on a busy computer.
const ANSWER_WAIT: Duration = Duration::from_secs(20);
/// So long the servers have to answer. Claude goes on without the others, too.
const SERVERS_WAIT: Duration = Duration::from_secs(20);
const ASK_AGAIN: Duration = Duration::from_millis(600);
/// The one that stands for "no choice".
const DEFAULT: &str = "default";
const FAMILIES: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];

struct Talk {
    child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
    asked: u32,
}

impl Talk {
    /// Starts it. Gives its first answer, which says what it has.
    async fn open(mut cmd: Command) -> Result<(Self, Value), String> {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let input = child.stdin.take().ok_or("it has no input")?;
        let output = child.stdout.take().ok_or("it has no output")?;
        let mut talk = Self {
            child,
            input,
            output: BufReader::new(output).lines(),
            asked: 0,
        };
        match talk.ask("initialize").await {
            Ok(answer) => Ok((talk, answer)),
            Err(e) => {
                talk.end();
                Err(e)
            }
        }
    }

    async fn ask(&mut self, what: &str) -> Result<Value, String> {
        self.asked += 1;
        let id = format!("owlroom-{}", self.asked);
        let question = json!({
            "type": "control_request", "request_id": id, "request": {"subtype": what},
        });
        let answer = async {
            let line = format!("{question}\n");
            self.input.write_all(line.as_bytes()).await.ok()?;
            loop {
                let line = self.output.next_line().await.ok()??;
                let Ok(mut said) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let answer = &mut said["response"];
                if answer["request_id"] == id.as_str() {
                    return Some(answer.take());
                }
            }
        };
        let answer = tokio::time::timeout(ANSWER_WAIT, answer).await;
        let mut answer = answer.map_err(|_| "no answer in time")?.ok_or("it ended")?;
        if answer["subtype"] == "error" {
            let why = answer["error"].as_str().unwrap_or("it does not know");
            return Err(format!("{what}: {why}"));
        }
        Ok(answer["response"].take())
    }

    /// Nobody waits for that.
    fn end(self) {
        drop(self.input);
        tokio::spawn(super::end(self.child));
    }
}

pub(super) async fn models(cmd: Command) -> Result<ModelOffers, String> {
    let (talk, answer) = Talk::open(cmd).await?;
    talk.end();
    let models = offers(&answer["models"]);
    if models.is_empty() {
        return Err("it named no models".into());
    }
    Ok(ModelOffers {
        models,
        usual: ModelChoice::default(),
    })
}

fn offers(models: &Value) -> Vec<ModelOffer> {
    let all = || models.as_array().into_iter().flatten();
    let behind = |one: &Value| {
        let id = one["resolvedModel"].as_str().or(one["value"].as_str());
        id.unwrap_or_default().to_string()
    };
    let usual = all().find(|one| one["value"] == DEFAULT).map(behind);
    let offer = |one: &Value| {
        let value = one["value"].as_str().filter(|value| *value != DEFAULT)?;
        let id = behind(one);
        let shown = one["displayName"].as_str().unwrap_or(value);
        let levels = one["supportedEffortLevels"].as_array();
        let levels = levels.into_iter().flatten().filter_map(Value::as_str);
        Some(ModelOffer {
            value: value.into(),
            name: name(shown, &id),
            description: about(one["description"].as_str().unwrap_or_default()),
            is_default: usual.as_ref() == Some(&id),
            // Its newest ones have a short name.
            older: value.starts_with("claude-"),
            efforts: levels.map(str::to_string).collect(),
            id,
        })
    };
    let mut offers: Vec<ModelOffer> = all().filter_map(offer).collect();
    // Without a short name for any of them none is an old one.
    if offers.iter().all(|one| one.older) {
        offers.iter_mut().for_each(|one| one.older = false);
    }
    offers
}

/// With its version. For some accounts Claude says only `Opus`.
fn name(shown: &str, id: &str) -> String {
    let family = shown.split(' ').next().unwrap_or_default();
    let rest = &shown[family.len()..];
    let has_version = rest.trim_start().starts_with(|c: char| c.is_ascii_digit());
    let known = family.to_lowercase();
    match version(id, &known) {
        Some(version) if !has_version && FAMILIES.contains(&known.as_str()) => {
            format!("{family} {version}{rest}")
        }
        _ => shown.to_string(),
    }
}

/// `5.6` of `claude-opus-5-6`, also with a date or `[1m]` after it.
fn version(id: &str, family: &str) -> Option<String> {
    let (_, rest) = id.split_once(&format!("{family}-"))?;
    let numbers = rest.split(['-', '[', '@', ':']);
    let numbers = numbers
        .take_while(|part| matches!(part.len(), 1 | 2) && part.bytes().all(|b| b.is_ascii_digit()));
    let numbers: Vec<_> = numbers.take(2).collect();
    (!numbers.is_empty()).then(|| numbers.join("."))
}

/// `Opus 5.6 · Best for everyday tasks` names it once more.
fn about(description: &str) -> Option<String> {
    let about = description
        .split_once(" · ")
        .map_or(description, |(_, rest)| rest);
    let about = about.trim();
    (!about.is_empty()).then(|| about.to_string())
}

pub(super) async fn servers(
    cmd: Command,
    set_up: &HashMap<String, ServerScope>,
    seen: impl Fn(&[ServerSeen]) + Send,
) -> Result<Vec<ServerSeen>, String> {
    let (mut talk, _) = Talk::open(cmd).await?;
    let until = Instant::now() + SERVERS_WAIT;
    let mut found: Option<Vec<ServerSeen>> = None;
    loop {
        let now = match talk.ask("mcp_status").await {
            Ok(answer) => listed(&answer, set_up),
            Err(e) => {
                talk.end();
                return found.ok_or(e);
            }
        };
        let waits = now.iter().any(|one| one.state == ServerState::Pending);
        if found.as_ref() != Some(&now) {
            seen(&now);
        }
        if !waits || Instant::now() >= until {
            talk.end();
            return Ok(now);
        }
        found = Some(now);
        tokio::time::sleep(ASK_AGAIN).await;
    }
}

fn listed(answer: &Value, set_up: &HashMap<String, ServerScope>) -> Vec<ServerSeen> {
    let all = answer["mcpServers"].as_array().into_iter().flatten();
    let one = |server: &Value| {
        let text = |key: &str| server[key].as_str().unwrap_or_default();
        let config = &server["config"];
        let address = config["url"].as_str();
        let command = config["command"].as_str();
        let state = state(text("status"));
        let tools = server["tools"].as_array().map(Vec::len);
        let name = server["name"].as_str()?;
        let handed = |scope| match scope {
            ServerScope::Session => set_up.get(name).copied().unwrap_or(scope),
            _ => scope,
        };
        Some(ServerSeen {
            name: called(name),
            kind: match address.is_some() || !matches!(text("transport"), "" | "stdio") {
                true => ServerKind::Web,
                false => ServerKind::ThisComputer,
            },
            scope: handed(scope(text("scope"), text("source"))),
            state,
            tools: tools.filter(|_| state == ServerState::Connected),
            error: server["error"].as_str().map(str::to_string),
            runs: address.and_then(site).or(command.and_then(program_name)),
        })
    };
    all.filter_map(one).collect()
}

/// Its group says where it comes from.
fn called(name: &str) -> String {
    let short = name.strip_prefix("claude.ai ");
    let short = short.or_else(|| name.strip_prefix("plugin:"));
    short.unwrap_or(name).to_string()
}

fn state(status: &str) -> ServerState {
    match status {
        "connected" => ServerState::Connected,
        "pending" => ServerState::Pending,
        "needs-auth" => ServerState::NeedsSignIn,
        "failed" => ServerState::Failed,
        "disabled" => ServerState::Off,
        _ => ServerState::Unknown,
    }
}

fn scope(scope: &str, source: &str) -> ServerScope {
    match (scope, source) {
        (_, "plugin") => ServerScope::Plugin,
        ("project", _) => ServerScope::Project,
        ("local", _) => ServerScope::ProjectOwn,
        ("claudeai", _) => ServerScope::Account,
        ("dynamic", _) => ServerScope::Session,
        // Of the person, or of who looks after the computer.
        _ => ServerScope::Everywhere,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Claude Code 2.1.358 answers, with less in it.
    fn answer() -> Value {
        let model = |value: &str, id: &str, name: &str, about: &str| {
            json!({
                "value": value, "resolvedModel": id, "displayName": name, "description": about,
                "supportedEffortLevels": ["low", "high"],
            })
        };
        json!([
            model("default", "claude-opus-5-6", "Default (recommended)", "Opus 5.6 · Best"),
            model("opus", "claude-opus-5-6", "Opus", "Opus 5.6 · Best for complex work"),
            model("opus[1m]", "claude-opus-5-6[1m]", "Opus (1M context)", ""),
            model("sonnet", "claude-sonnet-5-6", "Sonnet 5.6", "Efficient"),
            model("claude-haiku-4-5-20251001", "claude-haiku-4-5-20251001", "Haiku", ""),
            {"value": "their-own", "displayName": "Their model"},
        ])
    }

    #[test]
    fn every_model_has_its_version_and_what_the_command_takes() {
        let offers = offers(&answer());
        let short = offers.iter().map(|one| {
            (
                one.value.as_str(),
                one.name.as_str(),
                one.is_default,
                one.older,
            )
        });
        let expected = [
            ("opus", "Opus 5.6", true, false),
            ("opus[1m]", "Opus 5.6 (1M context)", false, false),
            ("sonnet", "Sonnet 5.6", false, false),
            ("claude-haiku-4-5-20251001", "Haiku 4.5", false, true),
            ("their-own", "Their model", false, false),
        ];
        assert_eq!(short.collect::<Vec<_>>(), expected);
        assert_eq!(
            offers[0].description.as_deref(),
            Some("Best for complex work")
        );
        assert_eq!(offers[0].efforts, ["low", "high"]);
        assert_eq!(offers[4].id, "their-own");
    }

    #[test]
    fn one_without_a_version_keeps_its_name() {
        assert_eq!(name("Opus", "arn:aws:bedrock:inference-profile/x"), "Opus");
        assert_eq!(
            name("Opus", "eu.anthropic.claude-opus-5-6-v1:0"),
            "Opus 5.6"
        );
        assert_eq!(name("Sonnet", "claude-sonnet-5"), "Sonnet 5");
    }

    #[test]
    fn servers_say_where_they_are_from_and_how_they_are() {
        let server = |name: &str, status: &str, scope: &str, source: &str, config: Value| {
            json!({"name": name, "status": status, "scope": scope, "source": source,
                "transport": config["type"], "config": config, "tools": [{"name": "a"}]})
        };
        let stdio =
            json!({"type": "stdio", "command": "/usr/bin/npx", "args": ["--key", "SECRET"]});
        let web = json!({"type": "http", "url": "https://mcp.example.com/SECRET"});
        let set_up = [
            ("shop", ServerScope::Project),
            ("graph", ServerScope::Project),
        ];
        let set_up = set_up.map(|(name, scope)| (name.to_string(), scope));
        let answer = json!({"mcpServers": [
            server("graph", "connected", "user", "user", stdio.clone()),
            server("team", "pending", "project", "project", stdio.clone()),
            server("mine", "failed", "local", "local", web),
            server("claude.ai Gmail", "needs-auth", "claudeai", "claudeai", json!({"type": "claudeai-proxy"})),
            server("plugin:pdf:view", "disabled", "dynamic", "plugin", stdio.clone()),
            server("owlroom", "connected", "dynamic", "dynamic", stdio.clone()),
            server("shop", "connected", "dynamic", "dynamic", stdio),
        ]});
        let found = listed(&answer, &set_up.into());
        let short = found
            .iter()
            .map(|one| (one.name.as_str(), one.scope, one.state));
        let expected = [
            ("graph", ServerScope::Everywhere, ServerState::Connected),
            ("team", ServerScope::Project, ServerState::Pending),
            ("mine", ServerScope::ProjectOwn, ServerState::Failed),
            ("Gmail", ServerScope::Account, ServerState::NeedsSignIn),
            ("pdf:view", ServerScope::Plugin, ServerState::Off),
            ("owlroom", ServerScope::Session, ServerState::Connected),
            // Handed over by Owlroom, which knows better.
            ("shop", ServerScope::Project, ServerState::Connected),
        ];
        assert_eq!(short.collect::<Vec<_>>(), expected);
        assert_eq!(found[0].tools, Some(1));
        assert_eq!(found[1].tools, None);
        assert_eq!(found[0].runs.as_deref(), Some("npx"));
        assert_eq!(found[2].runs.as_deref(), Some("mcp.example.com"));
        assert_eq!(found[3].kind, ServerKind::Web);
        assert!(!serde_json::to_string(&found).unwrap().contains("SECRET"));
    }

    #[cfg(unix)]
    fn says(script: &str) -> Command {
        let mut cmd = crate::process::command("sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn servers_are_asked_until_all_have_answered() {
        let script = r#"
            say() { echo "{\"type\":\"control_response\",\"response\":{\"subtype\":\"success\",\"request_id\":\"owlroom-$1\",\"response\":$2}}"; }
            read -r hello; echo '{"type":"system"}'; say 1 '{}'
            read -r one; say 2 '{"mcpServers":[{"name":"a","status":"pending"}]}'
            read -r two; say 3 '{"mcpServers":[{"name":"a","status":"connected"}]}'
            read -r more"#;
        let steps = std::sync::Mutex::new(Vec::new());
        let seen = |now: &[ServerSeen]| steps.lock().unwrap().push(now[0].state);
        let last = servers(says(script), &HashMap::new(), seen).await.unwrap();
        assert_eq!(last[0].state, ServerState::Connected);
        let steps = steps.into_inner().unwrap();
        assert_eq!(steps, [ServerState::Pending, ServerState::Connected]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_older_one_says_that_it_does_not_know() {
        let script = r#"read -r hello
            echo '{"type":"control_response","response":{"subtype":"error","request_id":"owlroom-1","error":"no"}}'
            read -r more"#;
        assert_eq!(models(says(script)).await.unwrap_err(), "initialize: no");
        assert_eq!(models(says("exit 1")).await.unwrap_err(), "it ended");
    }
}
