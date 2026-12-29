//! The conversations Claude has saved for the folder a session works in, to go
//! on with one of them.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::Serialize;
use serde_json::Value;

use super::super::NOT_FOUND;
use super::super::history::{one_line, preview};
use super::super::manager::ClaudeSessions;
use super::lines::{Forward, Line, complete_end};
use super::place::{Transcript, is_plain_name};
use super::row::{self, Item};
use super::{Body, title};
use crate::agent::naming::claude_project_dir_in;
use crate::model::ChatSession;

/// So many are read, the newest first. Claude's own list has all.
const MAX_SHOWN: usize = 100;
/// How far into a file the first message may be: attachments and what hooks
/// say can stand before it.
const MAX_HEAD: u64 = 2 << 20;
const MAX_TITLE_CHARS: usize = 100;

/// A conversation on the disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conversation {
    /// Claude's id for it.
    pub id: String,
    pub title: String,
    /// What a person wrote first, when that is not the title already.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub began_with: Option<String>,
    pub changed_ms: i64,
    /// Another session of the app has it, and Claude runs there. Two at once
    /// would not see what the other one does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_in: Option<OpenIn>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OpenIn {
    pub session_id: String,
    pub workspace_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Conversations {
    /// The one that was written to last comes first.
    pub found: Vec<Conversation>,
    /// There are older ones, which only Claude's own list has.
    pub has_more: bool,
}

impl ClaudeSessions {
    /// What `/resume` offers in the folder of `id`, without the conversation
    /// that the session has now.
    pub async fn conversations(self: &Arc<Self>, id: &str) -> Result<Conversations, String> {
        let (sessions, id) = (self.clone(), id.to_string());
        let look = tokio::task::spawn_blocking(move || sessions.earlier(&id));
        look.await.map_err(|e| e.to_string())?
    }

    fn earlier(&self, id: &str) -> Result<Conversations, String> {
        let host = self.host().ok_or(NOT_FOUND)?;
        let (folder, config) = self.chats.folders(&*host, id)?;
        let db = host.open_db()?;
        let names = db.claude_names().map_err(|e| e.to_string())?;
        let known = db.sessions_with_conversation();
        let known = known.map_err(|e| e.to_string())?;
        let runs_with = |claude_id: &str| {
            let mut of = known
                .iter()
                .filter(|one| one.session_id.as_deref() == Some(claude_id));
            of.find(|one| one.id != id && self.running(&one.id).is_some())
        };
        let now = self.chats.path(id);
        let own = match &now {
            Some(now) => stem(now.path()),
            None => known
                .iter()
                .find(|one| one.id == id)
                .and_then(|one| one.session_id.clone()),
        };
        let mut files = Vec::new();
        for folder in folders_of(&folder, &config, now.as_ref()) {
            files.extend(saved_in(&folder));
        }
        files.retain(|(_, claude_id, _)| Some(claude_id) != own.as_ref());
        files.sort_by_key(|(changed_ms, ..)| std::cmp::Reverse(*changed_ms));

        let mut files = files.into_iter();
        let mut found = Vec::new();
        for (changed_ms, claude_id, path) in files.by_ref() {
            let Some(transcript) = Transcript::named(&path.to_string_lossy(), &config) else {
                continue;
            };
            let Some(began_with) = first_message(&transcript) else {
                continue;
            };
            let title = given_name(&known, &claude_id).or_else(|| title::read(&transcript, &names));
            let (title, began_with) = match title {
                Some(title) => (title, Some(preview(&began_with))),
                None => (one_line(&began_with, MAX_TITLE_CHARS), None),
            };
            let open_in = runs_with(&claude_id).map(|one| OpenIn {
                session_id: one.id.clone(),
                workspace_id: one.workspace_id.clone(),
            });
            found.push(Conversation {
                began_with: began_with.filter(|text| *text != title),
                id: claude_id,
                title,
                changed_ms,
                open_in,
            });
            if found.len() == MAX_SHOWN {
                break;
            }
        }
        Ok(Conversations {
            found,
            has_more: files.next().is_some(),
        })
    }
}

/// The name a person gave the session of the app that has `claude_id`.
fn given_name(known: &[ChatSession], claude_id: &str) -> Option<String> {
    let mut named = known.iter().filter(|one| one.name_edited);
    let of = named.find(|one| one.session_id.as_deref() == Some(claude_id))?;
    Some(of.name.clone())
}

/// Where Claude saves what it does in `folder`. It names that after its own
/// cwd, which has no links, and `now` is a file there.
fn folders_of(folder: &Path, config: &Path, now: Option<&Transcript>) -> Vec<PathBuf> {
    let at = |folder: &str| claude_project_dir_in(config, folder);
    let real = folder.canonicalize().ok();
    let mut folders = vec![at(&folder.to_string_lossy())];
    folders.extend(real.map(|real| at(&crate::path::plain(&real))));
    folders.extend(now.map(|now| now.folder().to_path_buf()));
    let mut seen = Vec::new();
    folders.retain(|one| {
        let is_new = !seen.contains(one);
        seen.push(one.clone());
        is_new
    });
    folders
}

fn stem(path: &Path) -> Option<String> {
    Some(path.file_stem()?.to_str()?.to_string())
}

/// When it was changed, its id and its path, for each conversation in `folder`.
fn saved_in(folder: &Path) -> Vec<(i64, String, PathBuf)> {
    let Ok(entries) = folder.read_dir() else {
        return Vec::new();
    };
    let read = entries.flatten().filter_map(|entry| {
        let path = entry.path();
        if path.extension().is_none_or(|end| end != "jsonl") {
            return None;
        }
        // Older versions kept their subagents here too.
        let id = stem(&path).filter(|id| is_plain_name(id) && !id.starts_with("agent-"))?;
        let about = entry.metadata().ok().filter(|about| about.is_file())?;
        let changed = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some((i64::try_from(changed.as_millis()).ok()?, id, path))
    });
    read.collect()
}

/// What a person wrote first. `None` for a conversation without that, and for
/// one of a program, which Claude's own list leaves out too.
pub(super) fn first_message(transcript: &Transcript) -> Option<String> {
    let file = transcript.open().ok()??;
    let end = complete_end(&file).ok()?;
    let mut lines = Forward::new(&file, 0, end);
    while lines.offset < MAX_HEAD {
        let Line::Text(offset, text) = lines.next().ok()?? else {
            continue;
        };
        let Ok(line) = serde_json::from_slice::<Value>(&text) else {
            continue;
        };
        if line["entrypoint"]
            .as_str()
            .is_some_and(|by| by.starts_with("sdk"))
        {
            return None;
        }
        let items = row::read(&line, offset).map_or_else(Vec::new, |row| row.items);
        let mut words = items.into_iter().filter_map(|item| match item {
            Item::Entry(entry) => match entry.body {
                Body::Prompt { text, .. } => Some(text).filter(|text| !text.trim().is_empty()),
                _ => None,
            },
            _ => None,
        });
        if let Some(words) = words.next() {
            return Some(words);
        }
    }
    None
}

#[cfg(test)]
#[path = "earlier_tests.rs"]
mod tests;
