//! The commands of a Claude session. Claude Code runs them itself: they are
//! typed into its terminal, so this list only helps to find them. One that is
//! missing here is still sent.

use std::path::Path;

use serde::Serialize;

use super::{
    PROJECT_SKILL_DIRS, SlashCommand, collect_commands_from_dir, collect_plugin_prompts,
    collect_plugin_skills, collect_skills_from_dir,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Command,
    Skill,
}

/// A [`SlashCommand`], and for a Claude session where it belongs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedCommand {
    #[serde(flatten)]
    pub command: SlashCommand,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<Group>,
    /// It opens a panel in Claude's terminal.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub terminal: bool,
}

impl From<SlashCommand> for ListedCommand {
    fn from(command: SlashCommand) -> Self {
        Self {
            command,
            group: None,
            terminal: false,
        }
    }
}

const CHAT: bool = false;
const PANEL: bool = true;

/// From the menu of 2.1.354, without what makes no sense outside a terminal
/// of its own, such as `/exit`.
#[rustfmt::skip]
const OWN: &[(&str, bool, &str)] = &[
    ("add-dir", PANEL, "Add a working directory"),
    ("auto-mode-setup", PANEL, "Teach auto mode about your environment"),
    ("autocompact", PANEL, "Set how full the context gets before auto-summarizing"),
    ("batch", CHAT, "Plan a large change; background agents each open a PR"),
    ("branch", CHAT, "Create a branch of the current conversation at this point"),
    ("btw", PANEL, "Ask a side question without interrupting Claude"),
    ("bug", PANEL, "Report a bug or share your session"),
    ("cd", CHAT, "Move this session to a new working directory"),
    ("changelog", PANEL, "View release notes"),
    ("claude-api", CHAT, "Build and debug apps that use the Claude API"),
    ("clear", CHAT, "Start a new session with empty context; loops carry over, and the old one stays in /resume"),
    ("code-review", CHAT, "Review the current diff or a PR for bugs"),
    ("color", PANEL, "Set the prompt bar color for this session"),
    ("compact", CHAT, "Free up context by summarizing the conversation so far"),
    ("config", PANEL, "Open settings"),
    ("context", PANEL, "Show what fills the context"),
    ("copy", CHAT, "Copy the last response to clipboard (/copy 2 for the one before)"),
    ("dataviz", CHAT, "Chart and dashboard design guidance"),
    ("debug", CHAT, "Turn on debug logging and investigate problems"),
    ("deep-research", CHAT, "Research a question with many web searches and check what it finds"),
    ("diff", PANEL, "Toggle the diff panel showing uncommitted changes"),
    ("doctor", PANEL, "Check your setup and fix issues"),
    ("effort", PANEL, "Set the model's effort level"),
    ("export", PANEL, "Export this session to a file or clipboard"),
    ("fast", CHAT, "Toggle fast mode"),
    ("feedback", PANEL, "Send feedback to Anthropic or report a bug"),
    ("fewer-permission-prompts", CHAT, "Pre-approve safe read-only commands based on your usage"),
    ("focus", CHAT, "Toggle focus view: just your prompt, summary, and response"),
    ("fork", CHAT, "Copy this conversation into a new background session and keep working here"),
    ("goal", CHAT, "Set a goal Claude checks before stopping"),
    ("help", PANEL, "Show help and available commands"),
    ("hooks", PANEL, "View hook configurations for tool events"),
    ("init", CHAT, "Initialize a new CLAUDE.md file with codebase documentation"),
    ("insights", CHAT, "Generate a report analyzing your Claude Code sessions"),
    ("keybindings", PANEL, "Open your keyboard shortcuts file"),
    ("list-agents", PANEL, "List subagents, teammates, and other Claude sessions you can message"),
    ("login", PANEL, "Sign in with your Anthropic account"),
    ("logout", PANEL, "Sign out from your Anthropic account"),
    ("loop", CHAT, "Repeat a prompt or command on an interval (e.g. /loop 5m /foo)"),
    ("mcp", PANEL, "Manage MCP servers"),
    ("memory", PANEL, "Edit CLAUDE.md files and memory settings"),
    ("model", PANEL, "Switch model"),
    ("output-style", PANEL, "List output styles or switch to one"),
    ("permissions", PANEL, "Manage allow and deny tool permission rules"),
    ("plan", CHAT, "Turn on plan mode or view the plan"),
    ("plugin", PANEL, "Manage Claude Code plugins"),
    ("plugin-authoring", CHAT, "Write a mod: a live pane, view or behaviour change in Claude Code"),
    ("powerup", PANEL, "Learn Claude Code features in short lessons"),
    ("recap", CHAT, "Generate a one-line session recap now"),
    ("reload-plugins", CHAT, "Activate pending plugin changes in the current session"),
    ("reload-skills", CHAT, "Pick up skills added or changed on disk during this session"),
    ("rename", CHAT, "Rename the current conversation"),
    ("resume", PANEL, "Resume a previous session"),
    ("rewind", PANEL, "Restore earlier code, conversation, or both"),
    ("run", CHAT, "Launch this project's app to see your change working"),
    ("run-skill-generator", CHAT, "Create a skill that knows how to run this project's app"),
    ("sandbox", PANEL, "Configure the sandbox"),
    ("security-review", CHAT, "Complete a security review of the pending changes on the current branch"),
    ("simplify", CHAT, "Clean up the changed code without changing behavior"),
    ("skills", PANEL, "List available skills"),
    ("status", PANEL, "Show version, account, model, MCP servers, and setup warnings"),
    ("statusline", CHAT, "Set up the status line"),
    ("subtask", CHAT, "Send a subagent off with your full context; its result comes back here"),
    ("tasks", PANEL, "View and manage this session's background work"),
    ("team-onboarding", CHAT, "Help teammates ramp on Claude Code with a guide from your usage"),
    ("theme", PANEL, "Change the theme"),
    ("update-config", CHAT, "Change settings: hooks, permissions, environment variables"),
    ("usage", PANEL, "Show session cost, plan usage, and activity stats"),
    ("verify", CHAT, "Try your change and report if it works"),
    ("workflow-authoring", CHAT, "Load the reference for writing Workflow tool scripts"),
    ("workflows", PANEL, "Browse running and completed workflows"),
];

/// Claude Code's own, then those of the project, the user and the plugins.
pub fn claude_commands(project: Option<&Path>) -> Vec<ListedCommand> {
    let plugins = crate::plugin::enabled_plugin_install_paths(project);
    claude_commands_in(&crate::plugin::claude_config_dir(), &plugins, project)
}

fn claude_commands_in(
    config_dir: &Path,
    plugins: &[std::path::PathBuf],
    project: Option<&Path>,
) -> Vec<ListedCommand> {
    let own = OWN
        .iter()
        .map(|(name, terminal, description)| ListedCommand {
            command: SlashCommand::file_based(name.to_string(), description.to_string(), "builtin"),
            group: Some(Group::Command),
            terminal: *terminal,
        });
    let mut all: Vec<ListedCommand> = own.collect();
    if let Some(project) = project {
        add(&mut all, Group::Command, |found| {
            collect_commands_from_dir(&project.join(".claude/commands"), "project", found);
        });
        add(&mut all, Group::Skill, |found| {
            for dir in PROJECT_SKILL_DIRS {
                collect_skills_from_dir(&project.join(dir), "project", found);
            }
        });
    }
    add(&mut all, Group::Command, |found| {
        collect_commands_from_dir(&config_dir.join("commands"), "user", found);
    });
    add(&mut all, Group::Skill, |found| {
        collect_skills_from_dir(&config_dir.join("skills"), "user", found);
    });
    for path in plugins {
        add(&mut all, Group::Command, |found| {
            collect_plugin_prompts(path, found);
        });
        add(&mut all, Group::Skill, |found| {
            collect_plugin_skills(path, found);
        });
    }
    all
}

/// By name, and without those that are there already.
fn add(all: &mut Vec<ListedCommand>, group: Group, collect: impl FnOnce(&mut Vec<SlashCommand>)) {
    let mut found = Vec::new();
    collect(&mut found);
    found.retain(|new| {
        let is_same = |old: &ListedCommand| old.command.name.eq_ignore_ascii_case(&new.name);
        !all.iter().any(is_same)
    });
    found.sort_by(|a, b| a.name.cmp(&b.name));
    all.extend(found.into_iter().map(|command| ListedCommand {
        command,
        group: Some(group),
        terminal: false,
    }));
}

/// The most used first, the others as they were.
pub fn most_used_first(
    commands: &mut [ListedCommand],
    usage: &std::collections::HashMap<String, i64>,
) {
    let count = |one: &ListedCommand| usage.get(&one.command.name).copied().unwrap_or(0);
    commands.sort_by_key(|one| std::cmp::Reverse(count(one)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, description: &str) {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!("---\ndescription: {description}\n---\nDo it");
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn own_commands_come_first_and_then_the_nearest() {
        let dir = tempfile::tempdir().unwrap();
        let (user, project, plugin) = (
            dir.path().join("user"),
            dir.path().join("project"),
            dir.path().join("plug"),
        );
        write(&project, ".claude/commands/deploy.md", "of the project");
        write(&project, ".claude/commands/compact.md", "taken");
        write(&project, ".claude/skills/audit/SKILL.md", "a skill");
        write(&user, "commands/deploy.md", "of the user");
        write(&user, "commands/notes.md", "of the user");
        write(&user, "skills/draw/SKILL.md", "a skill");
        write(&plugin, "commands/go.md", "of the plugin");
        write(&plugin, "skills/see/SKILL.md", "a skill");
        let all = claude_commands_in(&user, &[plugin], Some(&project));
        let own = OWN.len();
        assert!(all[..own].iter().all(|one| one.command.source == "builtin"));
        let more: Vec<_> = all[own..]
            .iter()
            .map(|one| {
                (
                    one.command.name.as_str(),
                    one.command.source.as_str(),
                    one.group.unwrap(),
                )
            })
            .collect();
        let expected = [
            ("deploy", "project", Group::Command),
            ("audit", "project", Group::Skill),
            ("notes", "user", Group::Command),
            ("draw", "user", Group::Skill),
            ("plug:go", "plugin", Group::Command),
            ("plug:see", "plugin", Group::Skill),
        ];
        assert_eq!(more, expected);
    }

    #[test]
    fn the_app_only_offers_what_makes_sense_in_it() {
        let find = |name: &str| OWN.iter().find(|(own, ..)| *own == name);
        for name in ["exit", "terminal-setup", "tui", "ide", "background"] {
            assert!(find(name).is_none(), "{name}");
        }
        assert_eq!(find("model"), Some(&("model", PANEL, "Switch model")));
        assert!(!find("compact").unwrap().1);
        assert!(OWN.is_sorted_by_key(|(name, ..)| *name));
        for (name, _, description) in OWN {
            assert!(!name.starts_with('/') && !description.is_empty(), "{name}");
        }
    }

    #[test]
    fn json_only_has_more_for_claude() {
        let command = SlashCommand::file_based("a".into(), "b".into(), "user");
        let plain = serde_json::to_value(ListedCommand::from(command.clone())).unwrap();
        assert_eq!(plain, serde_json::to_value(&command).unwrap());
        let listed = ListedCommand {
            command,
            group: Some(Group::Skill),
            terminal: true,
        };
        let json = serde_json::to_value(listed).unwrap();
        assert_eq!(
            (json["group"].as_str(), json["terminal"].as_bool()),
            (Some("skill"), Some(true))
        );
    }

    #[test]
    fn used_ones_move_to_the_top() {
        let names = ["b", "a", "c"].map(|name| {
            ListedCommand::from(SlashCommand::file_based(name.into(), String::new(), "user"))
        });
        let mut all = names.to_vec();
        most_used_first(&mut all, &[("c".to_string(), 2)].into());
        let names: Vec<_> = all.iter().map(|one| one.command.name.as_str()).collect();
        assert_eq!(names, ["c", "b", "a"]);
    }
}
