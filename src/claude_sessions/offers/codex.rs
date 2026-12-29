//! Asks Codex, which has questions for both.

use std::path::Path;

use serde_json::{Value, json};
use tokio::process::Command;

use super::super::agents::ask;
use super::{
    ModelChoice, ModelOffer, ModelOffers, ServerKind, ServerScope, ServerSeen, ServerState, site,
};

/// Its own name for the apps of the person's ChatGPT account.
const APPS: &str = "codex_apps";

pub(super) async fn models(cmd: Command, folder: &Path) -> Result<ModelOffers, String> {
    let here = json!({"cwd": folder, "includeLayers": false});
    let asks = [("model/list", json!({})), ("config/read", here)];
    let [models, settings] = ask::codex(cmd, asks).await?;
    let models = offers(&models);
    if models.is_empty() {
        return Err("it named no models".into());
    }
    let own = |key: &str| settings["config"][key].as_str().map(str::to_string);
    let usual = ModelChoice {
        model: own("model").or(models
            .iter()
            .find(|one| one.is_default)
            .map(|one| one.id.clone())),
        effort: own("model_reasoning_effort"),
    };
    Ok(ModelOffers { models, usual })
}

fn offers(answer: &Value) -> Vec<ModelOffer> {
    let all = answer["data"].as_array().into_iter().flatten();
    let shown = all.filter(|one| one["hidden"] != true);
    let one = |one: &Value| {
        let id = one["model"].as_str().or(one["id"].as_str())?.to_string();
        let levels = one["supportedReasoningEfforts"].as_array();
        let levels = levels.into_iter().flatten();
        let levels = levels.filter_map(|level| level["reasoningEffort"].as_str());
        Some(ModelOffer {
            value: id.clone(),
            name: one["displayName"].as_str().unwrap_or(&id).to_string(),
            description: one["description"].as_str().map(str::to_string),
            is_default: one["isDefault"] == true,
            older: false,
            efforts: levels.map(str::to_string).collect(),
            id,
        })
    };
    shown.filter_map(one).collect()
}

pub(super) async fn servers(cmd: Command) -> Result<Vec<ServerSeen>, String> {
    let asks = [
        (
            "mcpServerStatus/list",
            json!({"detail": "toolsAndAuthOnly"}),
        ),
        ("config/read", json!({"includeLayers": false})),
    ];
    let [servers, settings] = ask::codex(cmd, asks).await?;
    if servers["data"].is_null() {
        return Err("this version does not say".into());
    }
    Ok(listed(&servers, &settings["config"]["mcp_servers"]))
}

fn listed(answer: &Value, settings: &Value) -> Vec<ServerSeen> {
    let all = answer["data"].as_array().into_iter().flatten();
    let one = |server: &Value| {
        let name = server["name"].as_str()?;
        let own = &settings[name];
        let address = server["httpUrl"].as_str().or(own["url"].as_str());
        let error = server["toolsError"].as_str().map(str::to_string);
        let tools = server["tools"].as_object().map(serde_json::Map::len);
        let state = match (server["authStatus"].as_str(), &error) {
            (Some("notLoggedIn"), _) => ServerState::NeedsSignIn,
            (_, Some(_)) => ServerState::Failed,
            _ => ServerState::Connected,
        };
        Some(ServerSeen {
            name: match name {
                APPS => "ChatGPT apps".into(),
                _ => name.into(),
            },
            kind: match address {
                Some(_) => ServerKind::Web,
                None => ServerKind::ThisComputer,
            },
            scope: match server["pluginId"].is_string() {
                true => ServerScope::Plugin,
                false if name == APPS => ServerScope::Account,
                false => ServerScope::Everywhere,
            },
            state,
            tools: tools.filter(|_| state == ServerState::Connected),
            error,
            runs: address
                .and_then(site)
                .or(own["command"].as_str().and_then(super::program_name)),
        })
    };
    all.filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Codex 0.180.0 answers, with less in it.
    #[test]
    fn models_have_their_own_levels() {
        let model = |id: &str, name: &str, hidden: bool, levels: &[&str]| {
            let levels: Vec<_> = levels
                .iter()
                .map(|l| json!({"reasoningEffort": l}))
                .collect();
            json!({"id": id, "model": id, "displayName": name, "hidden": hidden,
                "isDefault": id == "gpt-6.3-astra", "supportedReasoningEfforts": levels})
        };
        let offers = offers(&json!({"data": [
            model("gpt-6.3-astra", "GPT-6.3-Astra", false, &["low", "ultra"]),
            model("gpt-secret", "Secret", true, &[]),
            model("gpt-6-luna", "GPT-6-Luna", false, &["low"]),
        ]}));
        let short = offers
            .iter()
            .map(|one| (one.value.as_str(), one.name.as_str(), one.is_default));
        let expected = [
            ("gpt-6.3-astra", "GPT-6.3-Astra", true),
            ("gpt-6-luna", "GPT-6-Luna", false),
        ];
        assert_eq!(short.collect::<Vec<_>>(), expected);
        assert_eq!(offers[0].efforts, ["low", "ultra"]);
    }

    #[test]
    fn servers_say_what_is_wrong_with_them() {
        let server = |name: &str, auth: &str, error: Value, url: Value| json!({"name": name, "authStatus": auth, "toolsError": error, "httpUrl": url, "tools": {"a": {}}});
        let answer = json!({"data": [
            server("graph", "unsupported", Value::Null, Value::Null),
            server("codex_apps", "bearerToken", Value::Null, json!("https://chatgpt.com/x")),
            server("out", "notLoggedIn", json!("no token"), json!("http://localhost:1/mcp")),
            server("broken", "unsupported", json!("exit 1"), Value::Null),
        ]});
        let found = listed(
            &answer,
            &json!({"graph": {"command": "/bin/codegraph", "args": ["KEY"]}}),
        );
        let short = found
            .iter()
            .map(|one| (one.name.as_str(), one.scope, one.state));
        let expected = [
            ("graph", ServerScope::Everywhere, ServerState::Connected),
            ("ChatGPT apps", ServerScope::Account, ServerState::Connected),
            ("out", ServerScope::Everywhere, ServerState::NeedsSignIn),
            ("broken", ServerScope::Everywhere, ServerState::Failed),
        ];
        assert_eq!(short.collect::<Vec<_>>(), expected);
        assert_eq!(found[0].runs.as_deref(), Some("codegraph"));
        assert_eq!(found[2].runs.as_deref(), Some("localhost:1"));
    }
}
