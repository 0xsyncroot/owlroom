//! The list of a whole made-up home. The real `claude` 2.1.354 gave the same
//! names for each of these cases.

use super::*;
use serde_json::json;

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A command or skill file, with more lines in its front matter.
fn file(dir: &Path, name: &str, more: &str) {
    write(
        dir,
        name,
        &format!("---\ndescription: {name}\n{more}---\nDo\n"),
    );
}

struct Home {
    dir: tempfile::TempDir,
    settings: Vec<serde_json::Value>,
    more: Vec<PathBuf>,
}

impl Home {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            settings: Vec::new(),
            more: Vec::new(),
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// The names in a session that works in `folder`, without Claude's own.
    fn names(&self, folder: &str) -> Vec<String> {
        let all = self.list(folder).into_iter();
        let more = all.filter(|one| one.command.source != "builtin");
        let mut names: Vec<_> = more.map(|one| one.command.name).collect();
        names.sort_unstable();
        names
    }

    fn list(&self, folder: &str) -> Vec<ListedCommand> {
        let sources = Sources {
            config_dir: &self.at("home/.claude"),
            home: Some(self.at("home")),
            folder: Some(&self.at(folder)),
            more: &self.more,
            settings: ClaudeSettings::of(self.settings.clone()),
            plugins: Vec::new(),
            synced_skills: Vec::new(),
        };
        sources.list()
    }
}

#[test]
fn a_skill_is_listed_by_what_it_calls_itself() {
    let home = Home::new();
    let skills = home.at("home/.claude/skills");
    file(&skills, "plain/SKILL.md", "");
    file(&skills, "folder/SKILL.md", "name: \"other\" # a comment\n");
    file(&skills, "spaces/SKILL.md", "name: Has Spaces\n");
    file(&skills, "empty/SKILL.md", "name:\n");
    // Names that start something else already.
    file(&skills, "taken/SKILL.md", "name: plain\n");
    file(&skills, "own/SKILL.md", "name: compact\n");
    file(&skills, "twice/SKILL.md", "name: other\n");
    let expected = ["empty", "other", "own", "plain", "spaces", "taken", "twice"];
    assert_eq!(home.names("project"), expected);
    // A command always has the name of its file.
    file(&home.at("home/.claude/commands"), "go.md", "name: gone\n");
    assert!(home.names("project").contains(&"go".to_string()));
}

#[test]
fn from_two_with_one_name_the_one_that_claude_runs_is_listed() {
    let home = Home::new();
    file(&home.at("home"), ".claude/skills/a/SKILL.md", "");
    write(
        &home.at("project"),
        ".claude/skills/a/SKILL.md",
        "Of the project",
    );
    write(&home.at("project"), ".claude/commands/a.md", "A command");
    let all = home.list("project");
    let found: Vec<_> = all.iter().filter(|one| one.command.name == "a").collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].command.source, "user");
    assert_eq!(found[0].group, Some(Group::Skill));
    // A hidden one still stands before the others.
    file(
        &home.at("home"),
        ".claude/skills/a/SKILL.md",
        "user-invocable: false\n",
    );
    assert_eq!(home.names("project"), [""; 0]);
}

#[test]
fn what_claude_refuses_is_not_offered() {
    let mut home = Home::new();
    file(
        &home.at("home"),
        ".claude/skills/one/SKILL.md",
        "name: shown\n",
    );
    file(&home.at("home"), ".claude/commands/fe/two.md", "");
    // Claude Code does not read this folder, other agents do.
    file(&home.at("project"), ".agents/skills/three/SKILL.md", "");
    assert_eq!(home.names("project"), ["fe:two", "shown"]);
    let off = json!({"one": "off", "fe:two": "off", "simplify": "off", "compact": "off"});
    home.settings = vec![json!({"skillOverrides": off})];
    assert_eq!(home.names("project"), [""; 0]);
    // Of its own ones that works for skills only.
    let all = home.list("project");
    let has = |name: &str| all.iter().any(|one| one.command.name == name);
    assert!(has("compact") && !has("simplify"));
}

#[test]
fn folders_above_count_up_to_the_top_of_the_repository() {
    let home = Home::new();
    for at in ["", "repo/", "repo/packages/", "repo/packages/app/"] {
        let name = format!("in-{}", at.replace('/', "-"));
        let folder = home.at(at);
        file(&folder, &format!(".claude/skills/{name}s/SKILL.md"), "");
        file(&folder, &format!(".claude/commands/{name}c.md"), "");
    }
    std::fs::create_dir_all(home.at("repo/.git")).unwrap();
    let names = home.names("repo/packages/app");
    let expected = [
        "in-repo-c",
        "in-repo-packages-app-c",
        "in-repo-packages-app-s",
        "in-repo-packages-c",
        "in-repo-packages-s",
        "in-repo-s",
    ];
    assert_eq!(names, expected);
    // Without a repository it goes on to the home folder.
    file(&home.at("home/a"), ".claude/skills/above/SKILL.md", "");
    std::fs::create_dir_all(home.at("home/a/b")).unwrap();
    assert_eq!(home.names("home/a/b"), ["above"]);
}

#[test]
fn a_worktree_without_skills_has_those_of_the_main_checkout() {
    let home = Home::new();
    let (main, tree) = (home.at("main"), home.at("tree"));
    write(&main, ".git/worktrees/tree/commondir", "../..\n");
    write(&main, ".git/HEAD", "ref: refs/heads/main\n");
    let link = main.join(".git/worktrees/tree");
    write(&tree, ".git", &format!("gitdir: {}\n", link.display()));
    file(&main, ".claude/skills/draw/SKILL.md", "");
    file(&main, ".claude/commands/go.md", "");
    assert_eq!(home.names("tree"), ["draw", "go"]);
    file(&tree, ".claude/commands/own.md", "");
    assert_eq!(home.names("tree"), ["draw", "own"]);
    std::fs::create_dir_all(tree.join(".claude/skills")).unwrap();
    assert_eq!(home.names("tree"), ["own"]);
}

#[test]
fn added_folders_count_as_well() {
    let mut home = Home::new();
    file(&home.at("extra"), ".claude/skills/draw/SKILL.md", "");
    file(&home.at("extra"), ".claude/commands/s/go.md", "");
    assert_eq!(home.names("project"), [""; 0]);
    home.more = vec![home.at("extra")];
    assert_eq!(home.names("project"), ["draw", "s:go"]);
}

#[test]
fn a_skill_can_be_a_plugin_too() {
    let home = Home::new();
    let skills = home.at("home/.claude/skills");
    for name in ["both", "bare"] {
        file(&skills, &format!("{name}/SKILL.md"), "");
        let manifest = json!({ "name": name }).to_string();
        write(
            &skills,
            &format!("{name}/.claude-plugin/plugin.json"),
            &manifest,
        );
    }
    file(&skills, "both/skills/inner/SKILL.md", "");
    assert_eq!(home.names("project"), ["bare", "both", "both:inner"]);
}

#[test]
fn a_shared_folder_only_gives_a_plugin_what_its_marketplace_names() {
    let home = Home::new();
    let root = home.at("market");
    file(&root, "skills/pdf/SKILL.md", "name: pdf-reader\n");
    file(&root, "skills/art/SKILL.md", "");
    let mut plugin = EnabledPlugin {
        name: "docs".into(),
        skills: Some(json!(["./skills/pdf"])),
        is_whole_marketplace: true,
        ..EnabledPlugin::in_folder(root)
    };
    let names = |plugin: &EnabledPlugin| -> Vec<_> {
        let found = plugin_files::skills(plugin).into_iter();
        found.map(|one| one.called.unwrap_or(one.id)).collect()
    };
    assert_eq!(names(&plugin), ["docs:pdf-reader"]);
    plugin.skills = None;
    assert_eq!(names(&plugin), ["docs:art", "docs:pdf-reader"]);
}

#[test]
fn synced_ones_are_those_of_the_account_that_is_signed_in() {
    let home = Home::new();
    let config = home.at("home/.claude");
    for account in ["org-1_me", "org-1_somebody", "me_org-1"] {
        file(
            &config,
            &format!("skills/synced/{account}/for-{account}/SKILL.md"),
            "",
        );
        let plugin = format!("plugins/synced/{account}/viewer");
        file(&config, &format!("{plugin}/commands/open.md"), "");
    }
    let state = home.at("home/.claude.json");
    assert_eq!(synced::folder_of(&state), None);
    std::fs::write(&state, r#"{"numStartups": 3}"#).unwrap();
    assert_eq!(synced::folder_of(&state), None);
    let away = json!({"oauthAccount": {"accountUuid": "me", "organizationUuid": "../org"}});
    std::fs::write(&state, away.to_string()).unwrap();
    assert_eq!(synced::folder_of(&state), None);
    let account = json!({"accountUuid": "me", "organizationUuid": "org-1", "more": 1});
    std::fs::write(&state, json!({ "oauthAccount": account }).to_string()).unwrap();
    let folder = synced::folder_of(&state).unwrap();
    let skills = synced::skills(&config, &folder);
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].id, "anthropic-skills:for-org-1_me");
    // `synced` holds no skill itself.
    assert_eq!(home.names("project"), [""; 0]);

    let plugins = |settings: &ClaudeSettings| synced::plugins(&config, &folder, settings);
    let found = plugins(&ClaudeSettings::default());
    assert_eq!(found.len(), 1);
    assert_eq!(plugin_files::commands(&found[0])[0].id, "viewer:open");
    let off = json!({"enabledPlugins": {"viewer@synced": false}});
    assert_eq!(plugins(&ClaudeSettings::of(vec![off])).len(), 0);
}
