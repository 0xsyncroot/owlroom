//! The commands of a Claude session. Claude Code runs them itself: they are
//! typed into its terminal, so this list only helps to find them. One that is
//! missing here is still sent.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::files::{self, Found};
use super::{SlashCommand, plugin_files, synced};
use crate::plugin::{ClaudeSettings, EnabledPlugin};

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

/// Those of [`OWN`] that are skills, so that the settings can switch them off.
const OWN_SKILLS: &[&str] = &[
    "auto-mode-setup",
    "batch",
    "claude-api",
    "code-review",
    "dataviz",
    "debug",
    "deep-research",
    "doctor",
    "fewer-permission-prompts",
    "init",
    "insights",
    "loop",
    "plugin-authoring",
    "run",
    "run-skill-generator",
    "security-review",
    "simplify",
    "team-onboarding",
    "update-config",
    "verify",
    "workflow-authoring",
];

/// Where a session works, and what else its Claude Code reads.
#[derive(Debug, Clone, Copy, Default)]
pub struct Place<'a> {
    pub folder: Option<&'a Path>,
    /// The folders that it got with `--add-dir`.
    pub more: &'a [PathBuf],
    /// The config folder of the account it runs with, if somebody chose one.
    pub account_dir: Option<&'a Path>,
}

/// Only what every Claude Code has.
pub fn own_commands() -> Vec<ListedCommand> {
    let one = |(name, terminal, description): &(&str, bool, &str)| ListedCommand {
        command: SlashCommand::file_based(name.to_string(), description.to_string(), "builtin"),
        group: Some(Group::Command),
        terminal: *terminal,
    };
    OWN.iter().map(one).collect()
}

/// Claude Code's own, then those of the project, the user and the plugins.
pub fn claude_commands(place: Place) -> Vec<ListedCommand> {
    let config_dir = crate::plugin::claude_config_dir();
    let settings = ClaudeSettings::read(place.folder);
    let mut plugins = crate::plugin::enabled_plugins(place.folder, &settings);
    let account = synced::state_file(place.account_dir);
    let account = account.and_then(|state| synced::folder_of(&state));
    let mut synced_skills = Vec::new();
    if let Some(account) = account {
        synced_skills = synced::skills(&config_dir, &account);
        plugins.extend(synced::plugins(&config_dir, &account, &settings));
    }
    let sources = Sources {
        config_dir: &config_dir,
        home: dirs::home_dir(),
        folder: place.folder,
        more: place.more,
        settings,
        plugins,
        synced_skills,
    };
    sources.list()
}

/// Files with commands or skills.
struct Part {
    group: Group,
    source: &'static str,
    /// Its place in the list. The order of the parts is another: from two with
    /// the same name Claude Code takes the one of the first.
    row: usize,
    found: Vec<Found>,
}

struct Sources<'a> {
    config_dir: &'a Path,
    home: Option<PathBuf>,
    folder: Option<&'a Path>,
    more: &'a [PathBuf],
    settings: ClaudeSettings,
    plugins: Vec<EnabledPlugin>,
    synced_skills: Vec<Found>,
}

impl Sources<'_> {
    fn list(self) -> Vec<ListedCommand> {
        let is_off = |id: &str| self.settings.is_skill_off(id);
        let mut all = own_commands();
        all.retain(|ListedCommand { command, .. }| {
            !(OWN_SKILLS.contains(&command.name.as_str()) && is_off(&command.name))
        });

        let mut parts = self.parts();
        let mut ids: HashSet<String> = OWN.iter().map(|(name, ..)| name.to_string()).collect();
        for part in &mut parts {
            part.found.retain(|one| ids.insert(one.id.clone()));
        }
        // What a skill calls itself is free unless it starts another one.
        let mut names = ids;
        let mut more = Vec::new();
        for part in parts {
            for one in part.found {
                if one.hidden || (part.source != "plugin" && is_off(&one.id)) {
                    continue;
                }
                let called = one.called.filter(|name| names.insert(name.clone()));
                let name = called.unwrap_or(one.id);
                let command = SlashCommand::file_based(name, one.description, part.source);
                let listed = ListedCommand {
                    command,
                    group: Some(part.group),
                    terminal: false,
                };
                more.push((part.row, listed));
            }
        }
        more.sort_by(|(row, a), (other, b)| {
            row.cmp(other)
                .then_with(|| a.command.name.cmp(&b.command.name))
        });
        all.extend(more.into_iter().map(|(_, one)| one));
        all
    }

    fn parts(&self) -> Vec<Part> {
        let user_skills = self.config_dir.join("skills");
        let skill_dirs = self.project_dirs("skills");
        let skills = skill_dirs.iter().flat_map(|dir| files::skills_in(dir));
        let command_dirs = self.project_dirs("commands");
        let commands = command_dirs.iter().flat_map(|dir| files::commands_in(dir));
        let user_commands = files::commands_in(&self.config_dir.join("commands"));
        // Only skills and the commands of plugins can call themselves something.
        let by_file = |found: Vec<Found>| {
            let one = |one| Found {
                called: None,
                ..one
            };
            found.into_iter().map(one).collect()
        };
        let part = |group, source, row, found| Part {
            group,
            source,
            row,
            found,
        };
        let mut parts = vec![
            part(Group::Skill, "user", 3, files::skills_in(&user_skills)),
            part(Group::Skill, "project", 1, skills.collect()),
            part(Group::Command, "project", 0, by_file(commands.collect())),
            part(Group::Command, "user", 2, by_file(user_commands)),
            part(Group::Skill, "plugin", 4, self.synced_skills.clone()),
        ];
        let own_dir = self.folder.map(|folder| folder.join(".claude/skills"));
        let as_plugins = [Some(user_skills), own_dir].into_iter().flatten();
        let as_plugins = as_plugins.flat_map(|dir| plugin_files::among_skills(&dir));
        let as_plugins: Vec<_> = as_plugins.collect();
        for plugin in as_plugins.iter().chain(&self.plugins) {
            let row = parts.len();
            parts.push(part(
                Group::Command,
                "plugin",
                row,
                plugin_files::commands(plugin),
            ));
            parts.push(part(
                Group::Skill,
                "plugin",
                row + 1,
                plugin_files::skills(plugin),
            ));
        }
        parts
    }

    /// The folders with the project's `kind`, `skills` or `commands`: from
    /// where the session works up to the top of the repository, the nearest
    /// first, and those of the folders that it got besides.
    fn project_dirs(&self, kind: &str) -> Vec<PathBuf> {
        let in_claude = |folder: &Path| folder.join(".claude").join(kind);
        let mut dirs = Vec::new();
        for up in self.folder.into_iter().flat_map(Path::ancestors) {
            if self.home.as_deref() == Some(up) {
                break;
            }
            let dir = in_claude(up);
            let is_top = up.join(".git").exists();
            // They are often not in git. A worktree without them has those of
            // the main checkout.
            let main = (is_top && !dir.is_dir()).then(|| crate::git::main_checkout(up));
            dirs.push(match main.flatten() {
                Some(main) => in_claude(Path::new(&crate::path::plain(&main))),
                None => dir,
            });
            if is_top {
                break;
            }
        }
        dirs.extend(self.more.iter().map(|folder| in_claude(folder)));
        dirs
    }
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
#[path = "claude_tests.rs"]
mod whole_home_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, description: &str) {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!("---\ndescription: {description}\n---\nDo it");
        std::fs::write(path, text).unwrap();
    }

    fn claude_commands_in(
        config_dir: &Path,
        plugins: &[PathBuf],
        project: Option<&Path>,
    ) -> Vec<ListedCommand> {
        let plugins = plugins.iter().cloned().map(EnabledPlugin::in_folder);
        let sources = Sources {
            config_dir,
            home: None,
            folder: project,
            more: &[],
            settings: ClaudeSettings::default(),
            plugins: plugins.collect(),
            synced_skills: Vec::new(),
        };
        sources.list()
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
