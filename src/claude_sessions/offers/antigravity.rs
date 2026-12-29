//! Asks Antigravity, whose commands print a list.

use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use super::{
    ModelChoice, ModelOffer, ModelOffers, ServerKind, ServerScope, ServerSeen, ServerState,
    program_name, site,
};
use crate::agent::acp::split_level_suffix;
use crate::agent::antigravity_acp::parse_agy_model_listing;
use crate::usage::antigravity_account::stderr_shows_interactive_sign_in;

/// It asks its own server for the models.
const ANSWER_WAIT: Duration = Duration::from_secs(25);
/// From little to much, whatever the order it prints them in.
const LEVELS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

async fn output(mut cmd: Command, args: &[&str]) -> Result<String, String> {
    cmd.args(args).stdin(Stdio::null()).kill_on_drop(true);
    let output = tokio::time::timeout(ANSWER_WAIT, cmd.output()).await;
    let output = output.map_err(|_| "no answer in time")?;
    let output = output.map_err(|e| e.to_string())?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let (said, errors) = (text(&output.stdout), text(&output.stderr));
    let signed_out = [&said, &errors]
        .iter()
        .any(|t| stderr_shows_interactive_sign_in(t));
    match output.status.success() && !signed_out {
        true => Ok(said),
        false if signed_out => Err("nobody is signed in".into()),
        false => Err(errors.trim().to_string()),
    }
}

pub(super) async fn models(cmd: Command) -> Result<ModelOffers, String> {
    let models = offers(&output(cmd, &["models"]).await?);
    if models.is_empty() {
        return Err("it named no models".into());
    }
    Ok(ModelOffers {
        models,
        usual: ModelChoice::default(),
    })
}

/// One for all the levels of a model: `gemini-4-neon` for `gemini-4-neon-low`
/// and `gemini-4-neon-high`.
fn offers(listing: &str) -> Vec<ModelOffer> {
    let ids = listing
        .lines()
        .filter_map(|line| line.split_whitespace().next());
    let ids: Vec<_> = ids.filter_map(split_level_suffix).collect();
    let models = parse_agy_model_listing(listing).into_iter();
    let models = models.map(|model| {
        let levels = LEVELS.iter().filter(|level| {
            ids.iter()
                .any(|(family, own)| *family == model.id && own == *level)
        });
        let has_version = model.label.contains(|c: char| c.is_ascii_digit());
        ModelOffer {
            value: model.id.clone(),
            // Its name may leave the version out.
            description: (!has_version).then(|| model.id.clone()),
            name: model.label,
            efforts: levels.map(|level| level.to_string()).collect(),
            id: model.id,
            ..ModelOffer::default()
        }
    });
    models.collect()
}

pub(super) async fn servers(cmd: Command) -> Result<Vec<ServerSeen>, String> {
    Ok(listed(&output(cmd, &["mcp", "list"]).await?))
}

/// A table with a head: `NAME  TYPE  STATUS  COMMAND/URL`.
fn listed(table: &str) -> Vec<ServerSeen> {
    let mut lines = table.lines().skip_while(|line| !line.starts_with("NAME"));
    let Some(head) = lines.next() else {
        return Vec::new();
    };
    let at = |title: &str| head.find(title);
    let (Some(kind), Some(status), Some(runs)) = (at("TYPE"), at("STATUS"), at("COMMAND")) else {
        return Vec::new();
    };
    let one = |line: &str| {
        let cell = |from: usize, to: usize| {
            let line = line.get(from..)?;
            Some(line.get(..to - from).unwrap_or(line).trim().to_string())
        };
        let name = cell(0, kind).filter(|name| !name.is_empty())?;
        let runs = line.get(runs..).unwrap_or_default().trim();
        let address = site(runs);
        Some(ServerSeen {
            name,
            kind: match address.is_some() {
                true => ServerKind::Web,
                false => ServerKind::ThisComputer,
            },
            scope: ServerScope::Everywhere,
            state: match cell(status, runs_at(head))?.as_str() {
                "disabled" => ServerState::Off,
                _ => ServerState::Unknown,
            },
            tools: None,
            error: None,
            runs: address.or_else(|| program_name(runs.split_whitespace().next()?)),
        })
    };
    lines.filter_map(one).collect()
}

fn runs_at(head: &str) -> usize {
    head.find("COMMAND").unwrap_or(head.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Antigravity 1.6.4 prints it, with less in it.
    #[test]
    fn the_levels_of_a_model_are_one_choice() {
        let offers = offers(
            "gemini-4-neon-high\tGemini Neon (High)\n\
             gemini-4-neon-xhigh\tGemini Neon (XHigh)\n\
             gemini-4-neon-low\tGemini Neon (Low)\n\
             gemini-pro-orchestrator\tOrchestrator (Carbon)\n\
             claude-opus-5-5-low\tClaude Opus 5.5 (Low)\n\
             claude-opus-5-5-medium\tClaude Opus 5.5 (Medium)\n",
        );
        let short = offers.iter().map(|one| {
            (
                one.value.as_str(),
                one.name.as_str(),
                one.description.as_deref(),
                one.efforts.join(" "),
            )
        });
        let expected = [
            (
                "gemini-4-neon",
                "Gemini Neon",
                Some("gemini-4-neon"),
                "low high xhigh".to_string(),
            ),
            (
                "gemini-pro-orchestrator",
                "Orchestrator (Carbon)",
                Some("gemini-pro-orchestrator"),
                String::new(),
            ),
            (
                "claude-opus-5-5",
                "Claude Opus 5.5",
                None,
                "low medium".to_string(),
            ),
        ];
        assert_eq!(short.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn servers_come_from_a_table() {
        let found = listed(
            "NAME       TYPE   STATUS    COMMAND/URL\n\
             codegraph  stdio  enabled   /opt/codegraph serve --key SECRET\n\
             far        http   disabled  https://mcp.example.com/SECRET\n",
        );
        let short = found
            .iter()
            .map(|one| (one.name.as_str(), one.kind, one.state, one.runs.as_deref()));
        let expected = [
            (
                "codegraph",
                ServerKind::ThisComputer,
                ServerState::Unknown,
                Some("codegraph"),
            ),
            (
                "far",
                ServerKind::Web,
                ServerState::Off,
                Some("mcp.example.com"),
            ),
        ];
        assert_eq!(short.collect::<Vec<_>>(), expected);
        assert!(listed("No MCP servers configured.\n").is_empty());
    }
}
