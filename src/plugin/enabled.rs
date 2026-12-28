//! The plugins that Claude Code loads in a folder, and the settings that say
//! so. As the real `claude` 2.1.354 does it.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::{
    MarketplaceManifestFile, load_installed_plugins_file, load_marketplace_manifest,
    plugin_enabled_at, plugins_root, read_json_object, select_installation, user_settings_path,
};

/// A plugin that is switched on, and what its marketplace adds to it.
#[derive(Debug, Clone)]
pub struct EnabledPlugin {
    /// Its name in the marketplace. The one in its own manifest goes first.
    pub name: String,
    pub root: PathBuf,
    pub commands: Option<Value>,
    pub skills: Option<Value>,
    /// Its folder is the one of the whole marketplace, with the skills of
    /// other plugins in it.
    pub is_whole_marketplace: bool,
}

impl EnabledPlugin {
    /// One that no marketplace knows, named after its folder.
    pub fn in_folder(root: PathBuf) -> Self {
        let name = root.file_name().unwrap_or_default();
        Self {
            name: name.to_string_lossy().into_owned(),
            root,
            commands: None,
            skills: None,
            is_whole_marketplace: false,
        }
    }
}

/// The settings files that count in a folder, the strongest first.
#[derive(Debug, Default)]
pub struct ClaudeSettings(Vec<Value>);

impl ClaudeSettings {
    pub fn read(folder: Option<&Path>) -> Self {
        let mut files = Vec::new();
        if let Some(folder) = folder {
            // It isn't in git. So the one of the main checkout is there for
            // all of its worktrees, and beats their own.
            let main = crate::git::main_checkout(folder).map(|main| crate::path::plain(&main));
            files.extend(main.map(|main| Path::new(&main).join(".claude/settings.local.json")));
            files.push(folder.join(".claude/settings.local.json"));
            files.push(folder.join(".claude/settings.json"));
        }
        files.push(user_settings_path());
        let docs = files.iter().filter_map(|file| read_json_object(file).ok());
        Self(docs.collect())
    }

    #[cfg(test)]
    pub(crate) fn of(docs: Vec<Value>) -> Self {
        Self(docs)
    }

    /// What they say about a plugin, by its id `<name>@<marketplace>`.
    pub fn is_plugin_on(&self, id: &str) -> Option<bool> {
        self.0.iter().find_map(|doc| plugin_enabled_at(doc, id))
    }

    /// Whether they switch a skill or command off, by the name of its folder
    /// or file.
    pub fn is_skill_off(&self, id: &str) -> bool {
        let mut said = self.0.iter().map(|doc| &doc["skillOverrides"][id]);
        said.find(|said| !said.is_null())
            .is_some_and(|said| said == "off")
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KnownMarketplace {
    #[serde(default)]
    source: Value,
    #[serde(default)]
    install_location: Option<String>,
}

pub fn enabled_plugins(folder: Option<&Path>, settings: &ClaudeSettings) -> Vec<EnabledPlugin> {
    let known = read_json_object(&plugins_root().join("known_marketplaces.json"));
    let known = known.unwrap_or_default();
    let mut manifests: HashMap<String, Option<MarketplaceManifestFile>> = HashMap::new();
    let mut found = Vec::new();
    for (id, installs) in load_installed_plugins_file().plugins {
        if settings.is_plugin_on(&id) != Some(true) {
            continue;
        }
        // The settings decide where it is on, not the folder that somebody
        // installed it for.
        let install = select_installation(&installs, folder).or(installs.first());
        let Some(install) = install else { continue };
        let (name, market) = id.split_once('@').unwrap_or((&id, ""));
        let mut plugin = EnabledPlugin {
            name: name.to_string(),
            ..EnabledPlugin::in_folder(PathBuf::from(&install.install_path))
        };
        let known: KnownMarketplace =
            serde_json::from_value(known[market].clone()).unwrap_or_default();
        let place = known.install_location.as_deref();
        let manifest = manifests
            .entry(market.to_string())
            .or_insert_with(|| load_marketplace_manifest(market, place));
        let entry = manifest.iter().flat_map(|manifest| &manifest.plugins);
        if let Some(entry) = entry.into_iter().find(|entry| entry.name == name) {
            plugin.commands = entry.commands.clone();
            plugin.skills = entry.skills.clone();
            let inside = entry.source.as_ref().and_then(Value::as_str);
            plugin.is_whole_marketplace = inside.is_some_and(|path| {
                let mut parts = Path::new(path).components();
                parts.all(|part| part == Component::CurDir)
            });
            // A marketplace in a folder of this machine is used where it is.
            let live = place
                .zip(inside)
                .map(|(place, path)| Path::new(place).join(path.trim_start_matches("./")));
            if known.source["source"] == "directory"
                && let Some(live) = live.filter(|live| live.is_dir())
            {
                plugin.root = live;
            }
        }
        found.push(plugin);
    }
    found
}

#[cfg(test)]
#[path = "enabled_tests.rs"]
mod tests;
