use std::path::Path;

use owlroom::claude_sessions::{Viewer, clean_identity};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::private_file;

/// The name of a client that sent none.
pub const UNKNOWN_CLIENT: &str = "Unknown client";

/// A name for the pairing behind a session token that can be stored: the
/// token can't be told from it.
pub(crate) fn pairing_of(session_token: &str) -> String {
    let hash = Sha256::digest(session_token.as_bytes());
    hash.iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Generate a cryptographically random token encoded as URL-safe base64.
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32]; // 256 bits
    rand::thread_rng().fill(&mut bytes);
    base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, bytes)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub server: ServerSection,
    pub auth: AuthSection,
    #[serde(default)]
    pub sessions: Vec<SessionEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerSection {
    pub name: String,
    pub port: u16,
    pub bind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSection {
    pub pairing_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionEntry {
    pub token: String,
    pub name: String,
    /// What the person does, such as "BA". Empty for older clients.
    #[serde(default)]
    pub role: String,
    pub created_at: String,
    /// When they came or went last.
    pub last_seen: String,
    /// They disconnected on purpose: nobody waits for them to come back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
}

impl ServerConfig {
    pub fn load_or_create(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        if path.exists() {
            // Older versions let everybody on this machine read it.
            private_file::tighten(path);
            if let Some(folder) = path.parent() {
                private_file::tighten_own_folder(folder, &crate::config_dir());
            }
            let content = std::fs::read_to_string(path)?;
            let config: Self = toml::from_str(&content)?;
            Ok(config)
        } else {
            let hostname = gethostname::gethostname().to_string_lossy().to_string();
            let config = Self {
                server: ServerSection {
                    name: hostname,
                    port: crate::DEFAULT_PORT,
                    bind: "0.0.0.0".to_string(),
                },
                auth: AuthSection {
                    pairing_token: generate_token(),
                },
                sessions: Vec::new(),
            };
            config.save(path)?;
            Ok(config)
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let content = toml::to_string_pretty(self)?;
        private_file::write(path, content.as_bytes())?;
        Ok(())
    }

    pub fn regenerate_token(&mut self) {
        self.auth.pairing_token = generate_token();
        self.sessions.clear();
    }

    /// Validate a pairing token and issue a new session token.
    pub fn pair(&mut self, pairing_token: &str, client_name: &str) -> Option<String> {
        self.pair_as(pairing_token, client_name, "")
    }

    /// [`Self::pair`] for a person with a role. Name and role are cleaned.
    pub fn pair_as(&mut self, pairing_token: &str, name: &str, role: &str) -> Option<String> {
        if self.auth.pairing_token != pairing_token {
            return None;
        }
        let session_token = generate_token();
        let now = now_iso();
        self.sessions.push(SessionEntry {
            token: session_token.clone(),
            name: known_name(name),
            role: clean_identity(role),
            created_at: now.clone(),
            last_seen: now,
            left: false,
        });
        Some(session_token)
    }

    /// The name and role behind a session token, after taking over the ones
    /// the client sent. A name that is missing or empty changes nothing.
    pub fn identify(
        &mut self,
        session_token: &str,
        name: Option<&str>,
        role: Option<&str>,
    ) -> Option<(String, String)> {
        let session = self
            .sessions
            .iter_mut()
            .find(|s| s.token == session_token)?;
        if let Some(name) = name.map(clean_identity).filter(|name| !name.is_empty()) {
            session.name = name;
        }
        if let Some(role) = role {
            session.role = clean_identity(role);
        }
        Some((known_name(&session.name), session.role.clone()))
    }

    /// Forget a session token. Returns whether it existed.
    pub fn revoke_session(&mut self, session_token: &str) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|s| s.token != session_token);
        self.sessions.len() != before
    }

    /// Whether a session token is currently valid (without touching `last_seen`).
    pub fn has_session(&self, session_token: &str) -> bool {
        self.sessions.iter().any(|s| s.token == session_token)
    }

    /// Validate an existing session token. Returns true and updates last_seen if valid.
    pub fn validate_session(&mut self, session_token: &str) -> bool {
        if let Some(session) = self.sessions.iter_mut().find(|s| s.token == session_token) {
            session.last_seen = now_iso();
            session.left = false;
            true
        } else {
            false
        }
    }

    /// The connection of this session ended, on purpose or not.
    pub(crate) fn went(&mut self, session_token: &str, on_purpose: bool) {
        if let Some(session) = self.sessions.iter_mut().find(|s| s.token == session_token) {
            session.last_seen = now_iso();
            session.left |= on_purpose;
        }
    }

    /// Those who may come back, with the time they were seen last. A client
    /// that gave no name is nobody one could ask for.
    pub(crate) fn expected(&self) -> Vec<(Viewer, String)> {
        let sessions = self.sessions.iter();
        let expected = sessions.filter(|s| !s.left && known_name(&s.name) != UNKNOWN_CLIENT);
        expected
            .map(|s| (viewer(&s.token, &s.name, &s.role), s.last_seen.clone()))
            .collect()
    }
}

/// Each connection is a viewer of its own, even with the same token.
pub(crate) fn viewer(session_token: &str, name: &str, role: &str) -> Viewer {
    Viewer::new(format!("conn-{}", uuid::Uuid::new_v4()), name, role)
        .paired_as(pairing_of(session_token))
}

fn known_name(raw: &str) -> String {
    let name = clean_identity(raw);
    if name.is_empty() {
        return UNKNOWN_CLIENT.to_string();
    }
    name
}

fn now_iso() -> String {
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    // Simple ISO-8601 timestamp.
    let secs = dur.as_secs();
    let days = secs / 86400;
    let time_secs = secs % 86400;
    let hours = time_secs / 3600;
    let minutes = (time_secs % 3600) / 60;
    let seconds = time_secs % 60;

    // Approximate date from epoch days (good enough for last_seen timestamps).
    let (year, month, day) = epoch_days_to_date(days);
    format!("{year:04}-{month:02}-{day:02}T{hours:02}:{minutes:02}:{seconds:02}Z")
}

fn epoch_days_to_date(days: u64) -> (u64, u64, u64) {
    // Algorithm from http://howardhinnant.github.io/date_algorithms.html
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_of_an_older_server_still_loads() {
        let old = r#"
            [server]
            name = "s"
            port = 1
            bind = "0.0.0.0"
            [auth]
            pairing_token = "p"
            [[sessions]]
            token = "t"
            name = "phone"
            created_at = "x"
            last_seen = "x"
        "#;
        let mut config: ServerConfig = toml::from_str(old).unwrap();
        let known = config.identify("t", None, None).unwrap();
        assert_eq!(known, ("phone".to_string(), String::new()));
        assert!(
            toml::to_string_pretty(&config)
                .unwrap()
                .contains("role = \"\"")
        );
    }

    #[test]
    fn names_and_roles_are_cleaned_and_can_change() {
        let mut config: ServerConfig = toml::from_str(
            "sessions = []\n[server]\nname = \"s\"\nport = 1\nbind = \"\"\n[auth]\npairing_token = \"p\"",
        )
        .unwrap();
        assert!(config.pair_as("wrong", "a", "b").is_none());
        let token = config
            .pair_as("p", " Ma\u{202e}i\n", &"r".repeat(500))
            .unwrap();
        let (name, role) = config.identify(&token, None, None).unwrap();
        assert_eq!(name, "Mai");
        assert_eq!(role.len(), 40);
        let now = config.identify(&token, Some("\u{7}"), Some("BA")).unwrap();
        assert_eq!(now, ("Mai".to_string(), "BA".to_string()));
        // Nothing to see in it, and one like it from an earlier version.
        let now = config.identify(&token, Some("\u{3164}\u{ad}"), None);
        assert_eq!(now.unwrap().0, "Mai");
        config.sessions[0].name = "\u{3164}".into();
        let now = config.identify(&token, None, None).unwrap();
        assert_eq!(now.0, UNKNOWN_CLIENT);
        let token = config.pair_as("p", "\u{3164}", "").unwrap();
        let now = config.identify(&token, None, None).unwrap();
        assert_eq!(now.0, UNKNOWN_CLIENT);
        assert_eq!(
            config.identify(&token, Some("Bach"), None).unwrap().0,
            "Bach"
        );
        assert!(config.identify("other", Some("x"), None).is_none());

        let nameless = config.pair("p", "\r\n").unwrap();
        let known = config.identify(&nameless, None, None).unwrap();
        assert_eq!(known, (UNKNOWN_CLIENT.to_string(), String::new()));
    }

    /// The tokens in it let anybody in who can read it.
    #[cfg(unix)]
    #[test]
    fn only_the_owner_reads_the_config() {
        use crate::private_file::tests::{mode, set_mode};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new").join("server.toml");
        let config = ServerConfig::load_or_create(&path).unwrap();
        assert_eq!(mode(&path) & 0o077, 0);
        assert_eq!(mode(path.parent().unwrap()) & 0o077, 0);

        // As a version before this one left it.
        set_mode(&path, 0o644);
        let loaded = ServerConfig::load_or_create(&path).unwrap();
        assert_eq!(loaded.auth.pairing_token, config.auth.pairing_token);
        assert_eq!(mode(&path) & 0o077, 0);
        set_mode(&path, 0o666);
        // Shorter than what was there: nothing of the old text stays.
        let mut short = loaded;
        short.server.name.clear();
        short.save(&path).unwrap();
        assert_eq!(mode(&path) & 0o077, 0);
        ServerConfig::load_or_create(&path).unwrap();
    }

    /// `--config` may point into any folder, such as the home folder.
    #[cfg(unix)]
    #[test]
    fn a_folder_of_the_person_keeps_its_mode() {
        use crate::private_file::tests::{mode, set_mode};
        let dir = tempfile::tempdir().unwrap();
        set_mode(dir.path(), 0o755);
        ServerConfig::load_or_create(&dir.path().join("server.toml")).unwrap();
        assert_eq!(mode(dir.path()), 0o755);
    }
}
