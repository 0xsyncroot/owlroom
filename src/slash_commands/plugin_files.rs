//! The commands and skills of a plugin, under the names that Claude Code gives
//! them: `<plugin>:<command>`.

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::files::{self, Found};
use crate::plugin::EnabledPlugin;

#[derive(Debug, Default, Deserialize)]
struct Manifest {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    commands: Option<Value>,
    #[serde(default)]
    skills: Option<Value>,
}

fn manifest(plugin: &EnabledPlugin) -> Manifest {
    let read = |path: &PathBuf| {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    };
    let places = crate::plugin::plugin_manifest_candidate_paths(&plugin.root);
    places.iter().find_map(read).unwrap_or_default()
}

/// The folders in `dir`, a folder of skills, that are a plugin as well.
pub(super) fn among_skills(dir: &Path) -> Vec<EnabledPlugin> {
    let all = files::entries(dir).into_iter();
    let plugins = all.filter(|path| path.join(".claude-plugin/plugin.json").is_file());
    plugins.map(EnabledPlugin::in_folder).collect()
}

/// All in the usual folder. Claude Code only has them when the plugin names no
/// others, see [`commands`].
pub(super) fn usual_commands(plugin: &EnabledPlugin) -> Vec<Found> {
    let found = files::commands_in(&plugin.root.join("commands"));
    named(plugin, &manifest(plugin), found)
}

pub(super) fn commands(plugin: &EnabledPlugin) -> Vec<Found> {
    let manifest = manifest(plugin);
    let mut found = match &manifest.commands {
        Some(own) => listed_commands(&plugin.root, own),
        None => files::commands_in(&plugin.root.join("commands")),
    };
    if let Some(more) = &plugin.commands {
        found.extend(listed_commands(&plugin.root, more));
    }
    named(plugin, &manifest, found)
}

pub(super) fn skills(plugin: &EnabledPlugin) -> Vec<Found> {
    let manifest = manifest(plugin);
    let usual = plugin.root.join("skills");
    let more = plugin.skills.iter().flat_map(paths);
    let more: Vec<_> = more.filter_map(|path| inside(&plugin.root, path)).collect();
    // Several plugins that share the folder of their marketplace.
    let has_only_these = plugin.is_whole_marketplace && !more.is_empty();
    let mut found = match has_only_these {
        true => Vec::new(),
        false => files::skills_in(&usual),
    };
    let own = manifest.skills.iter().flat_map(paths);
    let own = own.filter_map(|path| inside(&plugin.root, path));
    let listed: Vec<_> = own.chain(more).collect();
    let is_skill = plugin
        .root
        .parent()
        .is_some_and(|dir| dir.ends_with("skills"));
    if listed.is_empty() && !usual.is_dir() && !is_skill {
        found.extend(files::skill_at(&plugin.root));
    }
    for path in listed {
        match files::skill_at(&path) {
            Some(one) => found.push(one),
            None => found.extend(files::skills_in(&path)),
        }
    }
    named(plugin, &manifest, found)
}

fn named(plugin: &EnabledPlugin, manifest: &Manifest, found: Vec<Found>) -> Vec<Found> {
    let own = manifest.name.as_deref().map(str::trim);
    let plugin = own.filter(|name| !name.is_empty()).unwrap_or(&plugin.name);
    let prefix = format!("{plugin}:");
    let with_prefix = |name: String| match name.starts_with(&prefix) {
        true => name,
        false => format!("{prefix}{name}"),
    };
    let one = |one: Found| Found {
        id: format!("{prefix}{}", one.id),
        called: one.called.map(with_prefix),
        ..one
    };
    found.into_iter().map(one).collect()
}

/// A path, or a list of them.
fn paths(value: &Value) -> Vec<&str> {
    match value {
        Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
        one => one.as_str().into_iter().collect(),
    }
}

/// `path` in the folder of the plugin. None when it leads out of there.
fn inside(root: &Path, path: &str) -> Option<PathBuf> {
    let mut parts = Path::new(path).components();
    let stays = parts.all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    stays.then(|| root.join(path.trim_start_matches("./")))
}

fn listed_commands(root: &Path, list: &Value) -> Vec<Found> {
    if let Value::Object(entries) = list {
        let all = entries.iter();
        return all
            .filter_map(|(name, about)| described(root, name, about))
            .collect();
    }
    let all = paths(list)
        .into_iter()
        .filter_map(|path| inside(root, path));
    let all = all.flat_map(|path| match path.is_dir() {
        true => match files::skill_at(&path) {
            Some(one) => vec![one],
            None => files::commands_in(&path),
        },
        false => files::command_at(&path).into_iter().collect(),
    });
    all.collect()
}

/// A command whose name and description stand in the manifest, with its text
/// in there or in a file.
fn described(root: &Path, name: &str, about: &Value) -> Option<Found> {
    let file = about["source"].as_str().and_then(|path| inside(root, path));
    let from_file = file.and_then(|path| files::command_at(&path));
    if from_file.is_none() && !about["content"].is_string() {
        return None;
    }
    let own = about["description"].as_str().map(str::to_string);
    let description = own.or_else(|| Some(from_file.as_ref()?.description.clone()));
    Some(Found {
        id: name.to_string(),
        called: None,
        description: description.unwrap_or_default(),
        hidden: from_file.is_some_and(|one| one.hidden),
    })
}
