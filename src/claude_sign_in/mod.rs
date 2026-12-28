//! How Claude sessions of this machine sign in: with what `claude` finds by
//! itself, or with an API key that a person saved in Owlroom.
//!
//! The key has a file of its own, apart from Claude Code's login, which
//! `claude auth logout` deletes as a whole. It leaves that file on two ways
//! only: to the address it was saved for, when it is checked, and to a
//! session's `claude`, which starts [`helper`] to get it. No argument,
//! variable, log line or answer to the UI has it.

mod address;
mod check;
pub mod helper;
mod route;
pub(crate) mod session;

use std::fmt;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

pub(crate) use address::ANTHROPIC;
pub use check::Check;
pub use session::{KeyInUse, SignIn, is_signed_in_here};

/// The error of a session that does not open because nobody is signed in.
/// The UI knows it by its first sentence, also from another machine, so keep
/// that one as it is.
pub const SIGNED_OUT: &str = "Claude is not signed in on this machine. Sign in in Owlroom on \
     this machine, or run claude auth login there.";

const FILE: &str = "claude-sign-in.json";
/// A shorter key shows none of its characters.
const SHOWN_FROM: usize = 12;

/// One change at a time: each one reads the file and replaces it.
static CHANGING: Mutex<()> = Mutex::new(());

/// What is in the file.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// New sessions use the key. It stays saved while they do not.
    in_use: bool,
    key: String,
    /// `None` is Anthropic.
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    check: Check,
}

impl Kept {
    /// Where the key goes.
    fn address(&self) -> &str {
        self.base_url.as_deref().unwrap_or(address::ANTHROPIC)
    }
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kept")
            .field("in_use", &self.in_use)
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

/// What people may see.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Status {
    /// New sessions use the saved key.
    pub in_use: bool,
    pub saved: Option<Saved>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Saved {
    /// `None` for a short key.
    pub last4: Option<String>,
    /// `None` is Anthropic.
    pub base_url: Option<String>,
    /// Where the key goes, in short.
    pub host: String,
    pub check: Check,
}

impl From<&Kept> for Status {
    fn from(kept: &Kept) -> Self {
        let key = kept.key.as_str();
        let last4 = (key.len() >= SHOWN_FROM).then(|| key[key.len() - 4..].to_string());
        Self {
            in_use: kept.in_use,
            saved: Some(Saved {
                last4,
                base_url: kept.base_url.clone(),
                host: address::host(kept.address()),
                check: kept.check,
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Saved,
    EmptyKey,
    /// Something that no key can be.
    NotAKey,
    /// Not an address of the web.
    BadUrl,
    /// It has a name or password in it.
    UrlLogin,
    /// The address does not accept the key.
    Refused,
}

/// The answer to [`Store::save`]. Only [`Outcome::Saved`] changed anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Saving {
    pub outcome: Outcome,
    /// Which address was asked, in short.
    pub host: Option<String>,
    pub status: Status,
}

/// The file with the saved key.
#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    /// The one of this machine.
    pub fn here() -> Self {
        Self::at(crate::path::owlroom_home().join(FILE))
    }

    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn status(&self) -> Status {
        self.saved().as_ref().map(Status::from).unwrap_or_default()
    }

    /// Save this key once its address did not refuse it. `turn_on` also makes
    /// new sessions use it; else that stays as it is.
    pub async fn save(&self, key: &str, base_url: &str, turn_on: bool) -> Result<Saving, String> {
        let refuse = |outcome, host| {
            Ok(Saving {
                outcome,
                host,
                status: self.status(),
            })
        };
        let key = key.trim();
        if key.is_empty() {
            return refuse(Outcome::EmptyKey, None);
        }
        if !is_key(key) {
            return refuse(Outcome::NotAKey, None);
        }
        let base_url = match address::clean(base_url) {
            Ok(base_url) => base_url,
            Err(address::Wrong::NoWeb) => return refuse(Outcome::BadUrl, None),
            Err(address::Wrong::Login) => return refuse(Outcome::UrlLogin, None),
        };
        let to = base_url.as_deref().unwrap_or(address::ANTHROPIC);
        let host = Some(address::host(to));
        let Some(check) = check::ask(to, key).await else {
            return refuse(Outcome::Refused, host);
        };
        let _one = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let was_on = self.saved().is_some_and(|kept| kept.in_use);
        let kept = Kept {
            in_use: turn_on || was_on,
            key: key.to_string(),
            base_url,
            check,
        };
        self.write(&kept)?;
        Ok(Saving {
            outcome: Outcome::Saved,
            host,
            status: Status::from(&kept),
        })
    }

    /// Whether new sessions use the saved key. Without one nothing changes.
    pub fn use_key(&self, on: bool) -> Result<Status, String> {
        let _one = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(mut kept) = self.saved() else {
            return Ok(Status::default());
        };
        if kept.in_use != on {
            kept.in_use = on;
            self.write(&kept)?;
        }
        Ok(Status::from(&kept))
    }

    /// Delete the key.
    pub fn remove(&self) -> Result<Status, String> {
        let _one = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(format!("Could not remove the API key: {e}"))
            }
            _ => Ok(Status::default()),
        }
    }

    /// `None` when nothing is saved. An error for a file that can't be read
    /// or makes no sense, without quoting it.
    fn load(&self) -> Result<Option<Kept>, String> {
        let damaged = |why: String| {
            let path = self.path.display();
            tracing::warn!(target: "owlroom::claude", %path, why, "could not read the saved API key");
            Err(format!(
                "Owlroom can't read its saved API key in {path}. Save the key again in Settings › \
                 Claude, or delete that file to use the Claude Code sign-in."
            ))
        };
        let text = match std::fs::read(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return damaged(e.to_string()),
        };
        let kept = match serde_json::from_slice::<Kept>(&text) {
            Ok(kept) => kept,
            // The error itself can quote the file.
            Err(e) => return damaged(format!("{:?} in line {}", e.classify(), e.line())),
        };
        // Used as it was checked, so it is not cleaned again.
        let is_address = |url: &str| matches!(address::clean(url), Ok(Some(_)));
        if !is_key(&kept.key) || !kept.base_url.as_deref().is_none_or(is_address) {
            return damaged("no usable key or address".into());
        }
        Ok(Some(kept))
    }

    /// The saved key, for a UI that shows a damaged file as none.
    fn saved(&self) -> Option<Kept> {
        self.load().ok().flatten()
    }

    /// Written beside its name first, so nobody reads half of it. On Unix the
    /// file belongs to this person alone from the start.
    fn write(&self, kept: &Kept) -> Result<(), String> {
        let write = || {
            let dir = self.path.parent().unwrap_or(Path::new("."));
            std::fs::create_dir_all(dir)?;
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            file.write_all(serde_json::to_string_pretty(kept)?.as_bytes())?;
            file.as_file().sync_all()?;
            file.persist(&self.path).map_err(|e| e.error)?;
            std::io::Result::Ok(())
        };
        write().map_err(|e| format!("Could not save the API key: {e}"))
    }
}

/// What a header can carry, and one word.
fn is_key(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
