//! What Claude reads when it starts: the instructions that people wrote, and
//! the notes it saved about the project. Claude Code reads these files by
//! itself; the app shows them, and saves what a person changes in the
//! instructions.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::NOT_FOUND;
use super::manager::ClaudeSessions;
use crate::agent::model_aliases::settings_files;
use crate::agent::naming::claude_project_dir_in;

/// Claude Code skips a longer file.
const MAX_INSTRUCTIONS: u64 = 4 * 1024 * 1024;
/// More than anybody would read.
const MAX_NOTE: u64 = 256 * 1024;
const MAX_NOTES: usize = 300;
/// Folders in the folder of the notes.
const MAX_DEPTH: usize = 3;

/// Why instructions were not saved: the file is not the one that was read.
pub const CHANGED_MEANWHILE: &str = "The file was changed meanwhile";

const BOM: &str = "\u{feff}";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Whose {
    /// Everybody on the project.
    Project,
    /// The person at this computer, in this project.
    Local,
    /// The person at this computer, in all projects.
    User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstructionFile {
    pub path: String,
    pub text: String,
    /// Names what was read, for saving. `None` while there is no such file.
    pub stamp: Option<String>,
    /// Too long, or not text: saving it would lose something.
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Instructions {
    pub project: InstructionFile,
    /// `None` for people on other machines, as is `user`.
    pub local: Option<InstructionFile>,
    pub user: Option<InstructionFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    pub path: String,
    pub title: String,
    /// Markdown, without what stands in front of it for Claude.
    pub text: String,
    pub saved_ms: Option<i64>,
    /// The list of the others, which Claude reads first.
    pub is_index: bool,
    /// There is more in the file.
    pub cut: bool,
}

/// The newest first, and the index last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notes {
    pub folder: String,
    pub notes: Vec<Note>,
}

impl ClaudeSessions {
    /// The instructions Claude gets in a session. `remote`: only those that
    /// everybody on the project has.
    pub async fn instructions(
        self: &Arc<Self>,
        id: &str,
        remote: bool,
    ) -> Result<Instructions, String> {
        self.look_in_folders(id, move |folder, config| {
            let file = |whose| path_of(whose, folder, config);
            if remote {
                let project = file(Whose::Project);
                let project = match leads_out_of(&project, folder) {
                    true => as_read(&project, None),
                    false => read(&project)?,
                };
                return Ok(Instructions {
                    project,
                    local: None,
                    user: None,
                });
            }
            Ok(Instructions {
                project: read(&file(Whose::Project))?,
                local: Some(read(&file(Whose::Local))?),
                user: Some(read(&file(Whose::User))?),
            })
        })
        .await
    }

    /// Save what a person wrote over the instructions that `stamp` names.
    /// Fails with [`CHANGED_MEANWHILE`] when they are not those any more.
    pub async fn save_instructions(
        self: &Arc<Self>,
        id: &str,
        whose: Whose,
        text: String,
        stamp: Option<String>,
    ) -> Result<InstructionFile, String> {
        self.look_in_folders(id, move |folder, config| {
            save(&path_of(whose, folder, config), &text, stamp.as_deref())
        })
        .await
    }

    /// What Claude saved about the project of a session.
    pub async fn notes(self: &Arc<Self>, id: &str) -> Result<Notes, String> {
        self.look_in_folders(id, |folder, config| {
            Ok(notes_in(&notes_folder(folder, config)))
        })
        .await
    }

    /// `look` gets the folder the session works in, and Claude's own one.
    async fn look_in_folders<T: Send + 'static>(
        self: &Arc<Self>,
        id: &str,
        look: impl FnOnce(&Path, &Path) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (sessions, id) = (self.clone(), id.to_string());
        let read = move || {
            let host = sessions.host().ok_or(NOT_FOUND)?;
            let (folder, config) = sessions.chats.folders(&*host, &id)?;
            look(&folder, &config)
        };
        let read = tokio::task::spawn_blocking(read).await;
        read.map_err(|e| e.to_string())?
    }
}

fn path_of(whose: Whose, folder: &Path, config: &Path) -> PathBuf {
    match whose {
        Whose::Project => {
            let (at_top, inside) = (
                folder.join("CLAUDE.md"),
                folder.join(".claude").join("CLAUDE.md"),
            );
            match !at_top.exists() && inside.exists() {
                true => inside,
                false => at_top,
            }
        }
        Whose::Local => folder.join("CLAUDE.local.md"),
        Whose::User => config.join("CLAUDE.md"),
    }
}

/// Whether `path` is a link to something that is not in `folder`.
fn leads_out_of(path: &Path, folder: &Path) -> bool {
    match (path.canonicalize(), folder.canonicalize()) {
        (Ok(path), Ok(folder)) => !path.starts_with(folder),
        _ => false,
    }
}

/// Up to one byte more than `max`. `None` when there is no such file.
fn bytes_of(path: &Path, max: u64) -> Result<Option<Vec<u8>>, String> {
    let failed = |e: std::io::Error| match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => Ok(None),
        _ => Err(format!("{} can't be read: {e}", path.display())),
    };
    // Asked first: a pipe would wait for somebody to write.
    match path.metadata() {
        Ok(found) if !found.is_file() => return Err(format!("{} is no file", path.display())),
        Ok(_) => {}
        Err(e) => return failed(e),
    }
    let mut bytes = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|file| file.take(max + 1).read_to_end(&mut bytes));
    match read {
        Ok(_) => Ok(Some(bytes)),
        Err(e) => failed(e),
    }
}

fn stamp_of(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

fn read(path: &Path) -> Result<InstructionFile, String> {
    Ok(as_read(path, bytes_of(path, MAX_INSTRUCTIONS)?))
}

fn as_read(path: &Path, bytes: Option<Vec<u8>>) -> InstructionFile {
    let stamp = bytes.as_deref().map(stamp_of);
    let mut bytes = bytes.unwrap_or_default();
    let is_long = is_cut(&mut bytes, MAX_INSTRUCTIONS);
    let read_only = is_long || std::str::from_utf8(&bytes).is_err();
    InstructionFile {
        path: crate::path::plain(path),
        text: plain_text(&bytes),
        stamp,
        read_only,
    }
}

fn is_cut(bytes: &mut Vec<u8>, max: u64) -> bool {
    let is_long = bytes.len() as u64 > max;
    bytes.truncate(max as usize);
    is_long
}

/// As a text box has it.
fn plain_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.strip_prefix(BOM).unwrap_or(&text);
    text.replace("\r\n", "\n")
}

fn save(path: &Path, text: &str, stamp: Option<&str>) -> Result<InstructionFile, String> {
    let before = bytes_of(path, MAX_INSTRUCTIONS)?;
    if before.as_deref().map(stamp_of).as_deref() != stamp {
        return Err(CHANGED_MEANWHILE.to_string());
    }
    if as_read(path, before.clone()).read_only || text.len() as u64 > MAX_INSTRUCTIONS {
        return Err(format!("{} can't be saved from here", path.display()));
    }
    // Nobody wrote anything.
    if before.is_none() && text.trim().is_empty() {
        return read(path);
    }
    let failed = |e: std::io::Error| format!("{} was not saved: {e}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    // Not a new file in its place: this one may be a link.
    std::fs::write(path, ends_like(&before.unwrap_or_default(), text)).map_err(failed)?;
    read(path)
}

/// `text` with the line ends and the mark that the file had.
fn ends_like(before: &[u8], text: &str) -> String {
    let first_end = before.iter().position(|b| *b == b'\n');
    let has_cr = first_end.is_some_and(|at| at > 0 && before[at - 1] == b'\r');
    let mut text = text.replace("\r\n", "\n");
    if has_cr {
        text = text.replace('\n', "\r\n");
    }
    if before.starts_with(BOM.as_bytes()) {
        text.insert_str(0, BOM);
    }
    text
}

/// Where Claude keeps its notes about the project in `folder`, see
/// <https://code.claude.com/docs/en/memory#storage-location>.
fn notes_folder(folder: &Path, config: &Path) -> PathBuf {
    if let Some(chosen) = chosen_folder(folder, config) {
        return chosen;
    }
    let main = crate::git::main_checkout(folder);
    let main = main.as_deref().unwrap_or(folder);
    // Claude names it after its own cwd, which has no links.
    let real = |path: &Path| path.canonicalize().map(|real| crate::path::plain(&real));
    let names = [main, folder].into_iter().flat_map(|path| {
        let as_given = path.to_string_lossy().into_owned();
        real(path).into_iter().chain([as_given])
    });
    let all: Vec<_> = names
        .map(|name| claude_project_dir_in(config, &name).join("memory"))
        .collect();
    let there = all.iter().find(|folder| folder.is_dir());
    there.unwrap_or(&all[0]).clone()
}

/// `autoMemoryDirectory` in the settings of Claude Code.
fn chosen_folder(folder: &Path, config: &Path) -> Option<PathBuf> {
    let files = settings_files(Some(config), Some(folder)).into_iter();
    let chosen = files.filter_map(|file| {
        let settings: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        let chosen = settings["autoMemoryDirectory"].as_str()?.trim();
        (!chosen.is_empty()).then(|| chosen.to_string())
    });
    let chosen = chosen.into_iter().next()?;
    let in_home = chosen
        .strip_prefix("~/")
        .or_else(|| chosen.strip_prefix("~\\"));
    match in_home {
        Some(rest) => Some(dirs::home_dir()?.join(rest)),
        None => Some(folder.join(chosen)),
    }
}

fn notes_in(folder: &Path) -> Notes {
    let mut files = Vec::new();
    find_notes(folder, MAX_DEPTH, &mut files);
    // Of too many the newest ones.
    files.sort_by_key(|(_, saved_ms)| std::cmp::Reverse(*saved_ms));
    files.truncate(MAX_NOTES);
    let notes = files.into_iter();
    let notes = notes.filter_map(|(path, saved_ms)| note(folder, &path, saved_ms));
    let mut notes: Vec<_> = notes.collect();
    notes.sort_by_key(|note| note.is_index);
    Notes {
        folder: crate::path::plain(folder),
        notes,
    }
}

fn find_notes(folder: &Path, depth: usize, found: &mut Vec<(PathBuf, Option<i64>)>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // Of the entry itself: links are not followed.
        let Ok(about) = entry.metadata() else {
            continue;
        };
        let path = entry.path();
        let is_note = path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("md"));
        if about.is_dir() && depth > 1 {
            find_notes(&path, depth - 1, found);
        } else if about.is_file() && is_note {
            let saved = about.modified().ok();
            let saved = saved.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
            found.push((path, saved.map(|since| since.as_millis() as i64)));
        }
    }
}

fn note(folder: &Path, path: &Path, saved_ms: Option<i64>) -> Option<Note> {
    let mut bytes = bytes_of(path, MAX_NOTE).ok()??;
    let cut = is_cut(&mut bytes, MAX_NOTE);
    let whole = plain_text(&bytes);
    let (head, text) = parts_of(&whole);
    let heading = || {
        let first = text.lines().find(|line| !line.trim().is_empty())?;
        let heading = first.strip_prefix('#')?.trim_start_matches('#').trim();
        (!heading.is_empty()).then(|| heading.to_string())
    };
    let title = field(head, "description")
        .or_else(|| field(head, "name"))
        .or_else(heading)
        .or_else(|| Some(path.file_stem()?.to_string_lossy().into_owned()))?;
    Some(Note {
        path: crate::path::plain(path),
        title,
        text: text.trim().to_string(),
        saved_ms,
        is_index: path == folder.join("MEMORY.md"),
        cut,
    })
}

/// What stands between two `---` in front of a note, and the note.
fn parts_of(text: &str) -> (&str, &str) {
    let parts = text.strip_prefix("---\n").and_then(|rest| {
        let (head, after) = rest.split_once("\n---")?;
        let is_line = after.is_empty() || after.starts_with('\n');
        is_line.then_some((head, after))
    });
    parts.unwrap_or(("", text))
}

/// The value of a field on one line.
fn field(head: &str, key: &str) -> Option<String> {
    let value = |line: &str| {
        Some(
            line.strip_prefix(key)?
                .strip_prefix(':')?
                .trim()
                .to_string(),
        )
    };
    let value = head.lines().find_map(value)?;
    // The text of these is on the lines below.
    if value.starts_with(['>', '|']) {
        return None;
    }
    let bare = ['"', '\''].iter().find_map(|quote| {
        let inside = value.strip_prefix(*quote)?.strip_suffix(*quote)?;
        Some(inside.replace("\\\"", "\"").replace("''", "'"))
    });
    Some(bare.unwrap_or(value)).filter(|value| !value.is_empty())
}

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;
