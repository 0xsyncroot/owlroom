//! What the program of a session has to choose from: its models, and the MCP
//! servers that it connects to.
//!
//! Each program is asked itself, in the folder and with the environment of
//! the session. So a model is called as its own menu calls it, and what is
//! new there is here without an update of this app. No prompt is sent: it
//! costs nothing.

mod antigravity;
mod claude;
mod codex;

use std::collections::HashMap;
use std::time::Duration;

use serde::Serialize;
use tokio::process::{Child, Command};

use super::NativeCommand;
use super::agents::SessionAgent;
use crate::db::RepositoryMcpServer;
use crate::mcp::{McpSource, rows_to_servers};

/// A program that gets no more input ends within so long, with all it started.
const END_WAIT: Duration = Duration::from_secs(3);

/// One model that a session can change to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ModelOffer {
    /// What the program takes for it, as in `/model opus`.
    pub value: String,
    /// The model behind it, as the conversation names it.
    pub id: String,
    /// With its version: `Opus 5.6`.
    pub name: String,
    pub description: Option<String>,
    /// The one without a choice.
    pub is_default: bool,
    /// The program still has it, and puts newer ones first.
    pub older: bool,
    pub efforts: Vec<String>,
}

/// A model and how much it thinks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ModelChoice {
    pub model: Option<String>,
    pub effort: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ModelOffers {
    pub models: Vec<ModelOffer>,
    /// What the person's own settings of the program say.
    pub usual: ModelChoice,
}

/// Where a server runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerKind {
    Web,
    ThisComputer,
}

/// For what it was set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerScope {
    /// Every project of this person.
    Everywhere,
    /// This project, for all who work on it.
    Project,
    /// This project, only for this person.
    ProjectOwn,
    /// The person's account, on every computer.
    Account,
    Plugin,
    /// Only this run: this app added it.
    Session,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerState {
    Connected,
    /// It did not answer yet.
    Pending,
    NeedsSignIn,
    Failed,
    Off,
    /// The program does not say before it needs the server.
    Unknown,
}

/// One MCP server, as the program of the session sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerSeen {
    pub name: String,
    pub kind: ServerKind,
    pub scope: ServerScope,
    pub state: ServerState,
    pub tools: Option<usize>,
    pub error: Option<String>,
    /// The program that it is, or its site. Never its arguments or the whole
    /// address: people put keys there.
    pub runs: Option<String>,
}

/// The models that the program behind `command` has. `command` is one of
/// `launch::question` or `agents::launch::question`.
pub async fn models(agent: SessionAgent, command: &NativeCommand) -> Result<ModelOffers, String> {
    let cmd = command_of(command);
    match agent {
        SessionAgent::Claude => claude::models(cmd).await,
        SessionAgent::Codex => codex::models(cmd, &command.cwd).await,
        SessionAgent::Antigravity => antigravity::models(cmd).await,
    }
}

/// Its MCP servers. `seen` gets them each time that something changed until
/// all have answered.
pub async fn servers(
    agent: SessionAgent,
    command: &NativeCommand,
    handed: &[RepositoryMcpServer],
    seen: impl Fn(&[ServerSeen]) + Send,
) -> Result<Vec<ServerSeen>, String> {
    let cmd = command_of(command);
    match agent {
        SessionAgent::Claude => {
            let set_up = set_up(handed);
            claude::servers(cmd, &set_up, seen).await
        }
        SessionAgent::Codex => codex::servers(cmd).await,
        SessionAgent::Antigravity => antigravity::servers(cmd).await,
    }
}

/// Where each of those was set up that Owlroom hands to Claude Code by itself.
/// Claude Code knows them only as given on its command line.
fn set_up(handed: &[RepositoryMcpServer]) -> HashMap<String, ServerScope> {
    let handed = rows_to_servers(handed).into_iter();
    handed
        .map(|(server, _)| {
            let scope = match server.source {
                McpSource::UserGlobalConfig => ServerScope::Everywhere,
                McpSource::UserProjectConfig | McpSource::RepoLocalConfig => {
                    ServerScope::ProjectOwn
                }
                McpSource::ProjectMcpJson => ServerScope::Project,
                McpSource::Plugin => ServerScope::Plugin,
            };
            (server.name, scope)
        })
        .collect()
}

fn command_of(command: &NativeCommand) -> Command {
    let mut cmd = crate::process::command(&command.program);
    cmd.args(&command.args).current_dir(&command.cwd);
    for key in &command.env_remove {
        cmd.env_remove(key);
    }
    cmd.envs(command.env.iter().map(|(key, value)| (key, value)));
    cmd
}

/// `child` has no input any more. It ends the servers that it started by
/// itself; killed, it would leave them behind on Windows.
pub(super) async fn end(mut child: Child) {
    if tokio::time::timeout(END_WAIT, child.wait()).await.is_ok() {
        return;
    }
    if let Some(pid) = child.id() {
        let _ = crate::agent::stop_agent(pid).await;
    }
    let _ = child.kill().await;
}

/// The program of a server without its folder, or nothing.
fn program_name(command: &str) -> Option<String> {
    let name = command.rsplit(['/', '\\']).next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The site of an address, without what may be a key in it.
fn site(address: &str) -> Option<String> {
    let url = url::Url::parse(address).ok()?;
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_may_be_a_key_is_left_out() {
        let of = |address| site(address);
        assert_eq!(
            of("https://me:pw@mcp.example.com/s/KEY?token=KEY").as_deref(),
            Some("mcp.example.com")
        );
        assert_eq!(
            of("http://localhost:18201/mcp").as_deref(),
            Some("localhost:18201")
        );
        assert_eq!(of("not an address"), None);
        assert_eq!(
            program_name(r"C:\Program Files\nodejs\npx.cmd").as_deref(),
            Some("npx.cmd")
        );
        assert_eq!(program_name("/usr/bin/python3").as_deref(), Some("python3"));
        assert_eq!(program_name(""), None);
    }
}
