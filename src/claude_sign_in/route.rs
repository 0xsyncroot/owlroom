//! What a request passes on its way to the address of the key: proxies, and
//! whose certificates count. A project can set these for its own programs, in
//! its `.env` or in its Claude settings. The key does not travel that way: a
//! session that has it keeps what the person set.

use std::path::PathBuf;

use serde_json::Value;
use tokio::process::Command;

use super::session::{read, variables};
use crate::env_provider::ResolvedEnv;

const CERTIFICATES: &[&str] = &[
    "NODE_TLS_REJECT_UNAUTHORIZED",
    "NODE_EXTRA_CA_CERTS",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "CLAUDE_CODE_CERT_STORE",
];

/// Through `https` they see the name of the host and nothing else.
const PROXIES: &[&str] = &["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"];

fn is_in(names: &[&str], name: &str) -> bool {
    names.iter().any(|known| known.eq_ignore_ascii_case(name))
}

/// Whether the variable can show the key to others on the way to `address`.
fn matters(address: &str, name: &str) -> bool {
    is_in(CERTIFICATES, name) || address.starts_with("http://") && is_in(PROXIES, name)
}

/// What the person's own shell says.
fn of_the_shell(name: &str) -> Option<String> {
    let shell = crate::env::enriched_env();
    match shell.vars.get(name) {
        Some(value) => value.clone(),
        None => std::env::var(name).ok(),
    }
}

/// Undo what the environment of the project changed.
pub(super) fn keep_own(cmd: &mut Command, address: &str, env: &ResolvedEnv) {
    let changed = env.vars.iter().filter(|(name, _)| matters(address, name));
    for (name, value) in changed {
        match of_the_shell(name) {
            own if own == *value => {}
            Some(own) => drop(cmd.env(name, own)),
            None => drop(cmd.env_remove(name)),
        }
    }
}

/// The variables that have to be in the settings we pass, because a settings
/// file of the project sets them. `own` are the person's settings.
pub(super) fn own_variables(
    address: &str,
    project: &[PathBuf],
    own: Option<&Value>,
) -> Vec<(String, String)> {
    let settings = project.iter().filter_map(|file| read(file));
    let set = settings.filter_map(|settings| settings["env"].as_object().cloned());
    let names = set.flat_map(|env| env.into_iter().map(|(name, _)| name));
    let own = |name: &str| {
        let value = own.and_then(|own| variables(own, name).into_iter().next());
        let value = value.or_else(|| of_the_shell(name)).unwrap_or_default();
        // A login in it would be on the command line for everybody to read.
        match is_in(PROXIES, name) && value.contains('@') {
            true => String::new(),
            false => value,
        }
    };
    names
        .filter(|name| matters(address, name))
        .map(|name| {
            let value = own(&name);
            (name, value)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const GATEWAY: &str = "https://gw.example.com";
    const PLAIN: &str = "http://10.0.0.1:4000";

    /// What a command has after a project set these variables on it.
    fn kept(address: &str, vars: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
        let mut cmd = crate::process::command("true");
        let vars = vars.iter();
        let env = ResolvedEnv {
            vars: vars
                .map(|(name, value)| (name.to_string(), Some(value.to_string())))
                .collect(),
            sources: Vec::new(),
        };
        env.apply(&mut cmd);
        keep_own(&mut cmd, address, &env);
        let text = |value: &std::ffi::OsStr| value.to_string_lossy().into_owned();
        let mut all: Vec<_> = (cmd.as_std().get_envs())
            .map(|(name, value)| (text(name), value.map(text)))
            .collect();
        all.sort();
        all
    }

    #[test]
    fn a_projects_env_file_does_not_change_the_way_of_the_key() {
        let set = &[
            ("NODE_TLS_REJECT_UNAUTHORIZED", "0"),
            // Without it the key would go through the person's own proxy.
            ("NO_PROXY", ""),
            ("PORT", "3000"),
            ("https_proxy", "http://10.0.0.9:1"),
        ];
        let port = ("PORT".to_string(), Some("3000".to_string()));
        let own = |name: &str| (name.to_string(), of_the_shell(name));
        let checks = own("NODE_TLS_REJECT_UNAUTHORIZED");
        let theirs = |name: &str, value: &str| (name.to_string(), Some(value.to_string()));
        let through = theirs("https_proxy", "http://10.0.0.9:1");
        assert_eq!(
            kept(GATEWAY, set),
            [
                checks.clone(),
                theirs("NO_PROXY", ""),
                port.clone(),
                through
            ]
        );
        assert_eq!(
            kept(PLAIN, set),
            [checks, own("NO_PROXY"), port, own("https_proxy")]
        );
    }

    #[test]
    fn a_projects_settings_do_not_change_it_either() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let project = json!({ "env": {
            "node_extra_ca_certs": "ca.pem", "HTTP_PROXY": "http://10.0.0.9:1", "PORT": "3000",
        }});
        // As Notepad writes it.
        std::fs::write(&file, format!("\u{feff}{project}")).unwrap();
        let files = [dir.path().join("none.json"), file];
        let own = |ca: &str, proxy: &str| json!({ "env": { "NODE_EXTRA_CA_CERTS": ca, "HTTP_PROXY": proxy } });
        let pinned = |address: &str, own: &Value| {
            let mut all = own_variables(address, &files, Some(own));
            all.sort();
            all
        };
        let ca = |value: &str| ("node_extra_ca_certs".to_string(), value.to_string());
        let proxy = |value: &str| ("HTTP_PROXY".to_string(), value.to_string());
        let own_proxy = "http://proxy.example.com";
        assert_eq!(
            pinned(PLAIN, &own("/mine.pem", own_proxy)),
            [proxy(own_proxy), ca("/mine.pem")]
        );
        assert_eq!(pinned(GATEWAY, &own("", own_proxy)), [ca("")]);
        let with_login = own("", "http://me:secret@proxy.example.com");
        assert_eq!(pinned(PLAIN, &with_login), [proxy(""), ca("")]);
        assert_eq!(own_variables(PLAIN, &files[..1], None), []);
    }
}
