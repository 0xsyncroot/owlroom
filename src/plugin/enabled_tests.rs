use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::tests::{ClaudeEnvGuard, ENV_LOCK};
use super::*;

fn write(file: PathBuf, value: &Value) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, value.to_string()).unwrap();
}

/// Plugins of the marketplace `m`, all switched on by the user.
fn install(config: &Path, source: &str, entries: Value) {
    let names: Vec<_> = entries.as_array().unwrap().iter().collect();
    let names = names.iter().map(|one| one["name"].as_str().unwrap());
    let ids = names.map(|name| format!("{name}@m"));
    let place = config.join("market");
    let (mut on, mut installed) = (json!({}), json!({}));
    for id in ids {
        on[&id] = json!(true);
        let root = config.join("cache").join(&id);
        installed[&id] = json!([{"scope": "user", "installPath": root}]);
    }
    write(config.join("settings.json"), &json!({"enabledPlugins": on}));
    let installed = json!({"version": 2, "plugins": installed});
    write(config.join("plugins/installed_plugins.json"), &installed);
    let known = json!({"m": {"source": {"source": source}, "installLocation": place}});
    write(config.join("plugins/known_marketplaces.json"), &known);
    let market = json!({"name": "m", "plugins": entries});
    write(place.join(".claude-plugin/marketplace.json"), &market);
}

fn plugins_in(config: &Path, folder: Option<&Path>) -> Vec<EnabledPlugin> {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|broken| broken.into_inner());
    let _env = ClaudeEnvGuard::override_with(Some(config), None);
    enabled_plugins(folder, &ClaudeSettings::read(folder))
}

#[test]
fn the_marketplace_may_add_skills_to_a_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let entries = json!([
        {"name": "docs", "source": "./", "skills": ["./skills/pdf"]},
        {"name": "other", "source": "./plugins/other", "commands": "./more"},
    ]);
    install(dir.path(), "github", entries);
    let found = plugins_in(dir.path(), None);
    let [docs, other] = &found[..] else {
        panic!("{found:?}")
    };
    assert_eq!(
        (docs.name.as_str(), docs.is_whole_marketplace),
        ("docs", true)
    );
    assert_eq!(docs.skills, Some(json!(["./skills/pdf"])));
    assert_eq!(docs.root, dir.path().join("cache/docs@m"));
    assert!(!other.is_whole_marketplace);
    assert_eq!(other.commands, Some(json!("./more")));
}

#[test]
fn a_marketplace_in_a_folder_is_used_where_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let entries = json!([
        {"name": "here", "source": "./plugins/here"},
        {"name": "gone", "source": "./plugins/gone"},
    ]);
    install(dir.path(), "directory", entries);
    let here = dir.path().join("market/plugins/here");
    std::fs::create_dir_all(&here).unwrap();
    let found = plugins_in(dir.path(), None);
    let roots: Vec<_> = found.into_iter().map(|plugin| plugin.root).collect();
    assert_eq!(roots, [dir.path().join("cache/gone@m"), here]);
}

#[test]
fn the_settings_decide_where_a_plugin_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let (config, project) = (dir.path().join("config"), dir.path().join("project"));
    install(&config, "github", json!([{"name": "a"}]));
    let elsewhere = json!([{
        "scope": "project", "projectPath": "/another/one", "installPath": "/a",
    }]);
    let installed = json!({"version": 2, "plugins": {"a@m": elsewhere}});
    write(config.join("plugins/installed_plugins.json"), &installed);
    let count = || plugins_in(&config, Some(&project)).len();
    assert_eq!(count(), 1);
    let off = json!({"enabledPlugins": {"a@m": false}});
    write(project.join(".claude/settings.json"), &off);
    assert_eq!(count(), 0);
}

/// A byte order mark, which some editors on Windows write.
#[test]
fn a_mark_before_the_settings_does_not_switch_the_plugins_off() {
    let dir = tempfile::tempdir().unwrap();
    install(dir.path(), "github", json!([{"name": "a"}]));
    let file = dir.path().join("settings.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("\u{feff}{text}")).unwrap();
    assert_eq!(plugins_in(dir.path(), None).len(), 1);
}

#[test]
fn a_worktree_has_the_local_settings_of_the_main_checkout() {
    let dir = tempfile::tempdir().unwrap();
    let (main, tree) = (dir.path().join("main"), dir.path().join("tree"));
    let git_dir = main.join(".git/worktrees/tree");
    std::fs::create_dir_all(&git_dir).unwrap();
    std::fs::write(git_dir.join("commondir"), "../..\n").unwrap();
    std::fs::write(main.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::create_dir_all(&tree).unwrap();
    let link = format!("gitdir: {}\n", git_dir.display());
    std::fs::write(tree.join(".git"), link).unwrap();

    let set = |folder: &Path, file: &str, a: &str| {
        let value = json!({"skillOverrides": {"a": a}});
        write(folder.join(".claude").join(file), &value);
    };
    let is_off = || ClaudeSettings::read(Some(&tree)).is_skill_off("a");
    assert!(!is_off());
    set(&tree, "settings.json", "off");
    assert!(is_off());
    set(&tree, "settings.local.json", "on");
    assert!(!is_off());
    set(&main, "settings.local.json", "off");
    assert!(is_off());
    // Still there for a person, only not for Claude itself.
    set(&main, "settings.local.json", "user-invocable-only");
    assert!(!is_off());
}
