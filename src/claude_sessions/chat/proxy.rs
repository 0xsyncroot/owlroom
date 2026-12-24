//! Keeps our hooks away from a proxy in Claude's own settings.
//!
//! The environment we start Claude with names our address in `NO_PROXY`, but
//! the `env` of a settings file wins over it. Older versions (seen with
//! 2.1.310 and 2.1.312) then send hooks through that proxy, which could read
//! what Claude says and answer its questions. Such a session gets none of the
//! hooks; its chat follows the transcript.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::super::shim::Program;
use super::state::lock;
use crate::agent::model_aliases::settings_files;
use crate::env_provider::ResolvedEnv;

/// The oldest version seen to reach this machine directly.
const DIRECT_SINCE: [u32; 3] = [2, 1, 354];
const VERSION_WAIT: Duration = Duration::from_secs(5);
const KEYS: &[&str] = &["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"];

/// Whether Claude, started like this, talks to our hooks without a proxy.
pub(in super::super) async fn is_avoided(
    config_dir: Option<&Path>,
    dir: &Path,
    claude: &Program,
    args: &[String],
    env: &ResolvedEnv,
) -> bool {
    let files = settings_files(config_dir, Some(dir));
    let may_have = files.iter().any(|file| file_names_one(file)) || args_name_one(args, dir);
    // Asking for the version takes a process, so only where it matters.
    !may_have || goes_direct(claude, dir, env).await
}

/// The person's own `--settings`, a file or the settings themselves.
fn args_name_one(args: &[String], dir: &Path) -> bool {
    let values = args.windows(2).filter(|pair| pair[0] == "--settings");
    let mut values = values.map(|pair| pair[1].trim());
    values.any(|value| match value.starts_with('{') {
        true => names_one(value),
        false => file_names_one(&dir.join(value)),
    })
}

/// One that can't be read may name a proxy.
fn file_names_one(file: &Path) -> bool {
    match std::fs::read_to_string(file) {
        Ok(text) => names_one(&text),
        Err(e) => !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory),
    }
}

fn names_one(settings: &str) -> bool {
    let Ok(settings) = serde_json::from_str::<Value>(settings) else {
        return true;
    };
    let mut set = settings["env"].as_object().into_iter().flatten();
    set.any(|(name, _)| KEYS.iter().any(|key| name.eq_ignore_ascii_case(key)))
}

async fn goes_direct(claude: &Program, dir: &Path, env: &ResolvedEnv) -> bool {
    /// With npm the program is `node`, and an argument says which Claude.
    type Key = (OsString, Vec<String>, Vec<Option<SystemTime>>);
    type Known = HashMap<Key, bool>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let changed = |file: &Path| std::fs::metadata(file).ok()?.modified().ok();
    let args = claude.leading_args.iter().map(Path::new);
    let files = std::iter::once(Path::new(&claude.program)).chain(args);
    let changed = files.map(changed).collect();
    let key = (claude.program.clone(), claude.leading_args.clone(), changed);
    if let Some(known) = lock(&KNOWN).as_ref().and_then(|known| known.get(&key)) {
        return *known;
    }
    let mut cmd = crate::process::command(&claude.program);
    cmd.args(&claude.leading_args).arg("--version");
    cmd.current_dir(dir).kill_on_drop(true);
    env.apply(&mut cmd);
    let Ok(Ok(output)) = tokio::time::timeout(VERSION_WAIT, cmd.output()).await else {
        return false;
    };
    let version = version_in(&String::from_utf8_lossy(&output.stdout));
    let direct = version.is_some_and(|version| version >= DIRECT_SINCE);
    lock(&KNOWN).get_or_insert_default().insert(key, direct);
    direct
}

/// From `2.1.354 (Claude Code)`.
fn version_in(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split_whitespace().next()?.splitn(3, '.');
    let mut next = || {
        let part = parts.next()?;
        let end = part.find(|c: char| !c.is_ascii_digit());
        part[..end.unwrap_or(part.len())].parse().ok()
    };
    Some([next()?, next()?, next()?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_is_found_wherever_claude_reads_settings() {
        let dir = tempfile::tempdir().unwrap();
        let args = |value: &str| vec!["--settings".to_string(), value.to_string()];
        let names = |value: &str| args_name_one(&args(value), dir.path());
        assert!(names(r#"{"env":{"https_proxy":"http://x"}}"#));
        assert!(!names(r#"{"env":{"FOO":"1"},"HTTP_PROXY":1}"#));
        assert!(!names("missing.json"));
        let file = |text: &str| std::fs::write(dir.path().join("own.json"), text).unwrap();
        file(r#"{"env":{"ALL_PROXY":"x"}}"#);
        assert!(names("own.json"));
        file("{}");
        assert!(!names("own.json"));
        // What can't be read may have one.
        file("{ not json");
        assert!(names("own.json"));
        assert!(file_names_one(dir.path()));
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert_eq!(version_in("2.1.354 (Claude Code)\n"), Some([2, 1, 354]));
        assert_eq!(version_in("2.1.360-beta.1"), Some([2, 1, 360]));
        assert!(version_in("2.1.99").unwrap() < DIRECT_SINCE);
        for text in ["", "claude", "2.1", "v2.1.354"] {
            assert_eq!(version_in(text), None, "{text}");
        }
    }
}
