//! The skills of Codex, as Codex itself lists them: it alone knows which of
//! its folders and plugins count, and what is switched off.

use std::path::Path;

use serde_json::{Value, json};

use super::{SessionAgent, ask, launch};
use crate::agent::environment::build_agent_command;
use crate::claude_sessions::shim;
use crate::slash_commands::SlashCommand;
use crate::slash_commands::claude::{Group, ListedCommand};

/// Stands for Codex as [`SlashCommand::source`].
const SOURCE: &str = "codex";

/// The skills that a session of Codex in `folder` can use. It runs one that is
/// named as `$name` in a message.
pub async fn codex_skills(folder: &Path) -> Result<Vec<ListedCommand>, String> {
    let codex = SessionAgent::Codex;
    let missing = || crate::missing_cli::format_err(codex.program());
    let program = launch::program(codex).await.ok_or_else(missing)?;
    let program = shim::resolve(program.as_os_str())?;
    crate::missing_cli::precheck_cwd(folder)?;
    let mut args = program.leading_args;
    args.push("app-server".into());
    let built = build_agent_command(&program.program, &args, folder, None).await;
    let mut cmd = built.command;
    crate::process::sanitize_codex_subprocess_env(&mut cmd);
    let here = json!({"cwds": [folder], "forceReload": true});
    let [skills] = ask::codex(cmd, [("skills/list", here)]).await?;
    Ok(listed(&skills))
}

fn listed(answer: &Value) -> Vec<ListedCommand> {
    let all = answer["data"].as_array().into_iter().flatten();
    let skills = all.flat_map(|of| of["skills"].as_array().into_iter().flatten());
    let on = skills.filter(|skill| skill["enabled"] == true);
    let one = |skill: &Value| {
        let short = skill["interface"]["shortDescription"].as_str();
        let about = short.or(skill["description"].as_str()).unwrap_or_default();
        let name = skill["name"].as_str()?.to_string();
        Some(ListedCommand {
            command: SlashCommand::file_based(name, about.to_string(), SOURCE),
            group: Some(Group::Skill),
            terminal: false,
        })
    };
    let mut found: Vec<_> = on.filter_map(one).collect();
    // `$name` can only mean one of two with that name.
    found.sort_by(|a, b| a.command.name.cmp(&b.command.name));
    found.dedup_by(|b, a| a.command.name == b.command.name);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Codex 0.180.0 answers, with less in it.
    #[test]
    fn only_what_is_switched_on_is_listed() {
        let skill = |name: &str, on: bool, short: Value| {
            json!({
                "name": name, "description": format!("Long text about {name}"), "enabled": on,
                "interface": {"shortDescription": short}, "path": "/s/SKILL.md", "scope": "user",
            })
        };
        let skills = json!([
            skill("review", true, json!("Reviews")),
            skill("off", false, Value::Null),
            skill("kplug:draw", true, Value::Null),
            skill("review", true, json!("Another one")),
            {"name": "bare", "description": "No interface", "enabled": true},
        ]);
        let answer = json!({"data": [{"cwd": "/w", "skills": skills, "errors": []}]});
        let found = listed(&answer);
        let shown = found.iter().map(|one| &one.command);
        let shown: Vec<_> = shown
            .map(|one| (one.name.as_str(), one.description.as_str()))
            .collect();
        let expected = [
            ("bare", "No interface"),
            ("kplug:draw", "Long text about kplug:draw"),
            ("review", "Reviews"),
        ];
        assert_eq!(shown, expected);
        assert!(found.iter().all(|one| one.command.source == "codex"));
        // An older Codex doesn't know the question.
        assert!(listed(&Value::Null).is_empty());
    }
}
