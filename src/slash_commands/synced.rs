//! What claude.ai puts into the folder of Claude Code: the skills and plugins
//! of a person there, in a folder for each account.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::files::{self, Found};
use crate::plugin::{ClaudeSettings, EnabledPlugin};

/// The name that Claude Code puts before these skills.
const PREFIX: &str = "anthropic-skills";
/// Stands for the marketplace in the settings.
const MARKET: &str = "synced";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    oauth_account: Option<Account>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    account_uuid: String,
    organization_uuid: String,
}

/// The folder of the account that is signed in, going by the state file that
/// Claude Code keeps beside its settings. None without a sign-in.
pub(super) fn folder_of(state: &Path) -> Option<String> {
    let state: State = serde_json::from_slice(&std::fs::read(state).ok()?).ok()?;
    let account = state.oauth_account?;
    let ids = [account.organization_uuid, account.account_uuid];
    let is_id = |id: &String| crate::claude_accounts::is_valid_account_id(id);
    ids.iter().all(is_id).then(|| ids.join("_"))
}

/// Where that file is: in the folder that somebody chose, else in the home
/// folder beside the usual one.
pub(super) fn state_file(account_dir: Option<&Path>) -> Option<PathBuf> {
    let chosen = std::env::var_os(crate::claude_accounts::CLAUDE_CONFIG_DIR_ENV);
    let chosen = account_dir.map(PathBuf::from).or(chosen.map(PathBuf::from));
    Some(chosen.or_else(dirs::home_dir)?.join(".claude.json"))
}

pub(super) fn skills(config_dir: &Path, folder: &str) -> Vec<Found> {
    let dir = config_dir.join("skills").join(MARKET).join(folder);
    let found = files::skills_in(&dir).into_iter();
    let named = found.map(|one| Found {
        id: format!("{PREFIX}:{}", one.id),
        called: None,
        ..one
    });
    named.collect()
}

/// They are on until somebody switches them off.
pub(super) fn plugins(
    config_dir: &Path,
    folder: &str,
    settings: &ClaudeSettings,
) -> Vec<EnabledPlugin> {
    let dir = config_dir.join("plugins").join(MARKET).join(folder);
    let all = files::entries(&dir)
        .into_iter()
        .filter(|path| path.is_dir());
    let is_on = |plugin: &EnabledPlugin| {
        let id = format!("{}@{MARKET}", plugin.name);
        settings.is_plugin_on(&id) != Some(false)
    };
    all.map(EnabledPlugin::in_folder).filter(is_on).collect()
}
