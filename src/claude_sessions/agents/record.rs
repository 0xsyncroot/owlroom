//! The conversation file that all agents of a session share.
//!
//! It is one of Claude Code's: `<config>/projects/<folder>/<id>.jsonl`. We
//! write to it only while Claude does not run.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::super::chat;
use super::SessionAgent;
use super::chain::{Backward, CHUNK};
use super::talk::{self, Talk, marked};

/// A larger one is copied from its last compaction on. Claude would read no
/// more of it either.
const MAX_COPY: u64 = 64 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record {
    pub path: PathBuf,
    pub id: String,
}

/// What makes a line a part of the conversation. The rest is Claude Code's
/// bookkeeping about the file it stands in.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Links<'a> {
    #[serde(borrow, rename = "uuid")]
    _uuid: std::borrow::Cow<'a, str>,
    #[serde(borrow, default)]
    session_id: Option<std::borrow::Cow<'a, str>>,
    #[serde(default)]
    is_sidechain: bool,
}

fn links(line: &[u8]) -> Option<Links<'_>> {
    serde_json::from_slice(line).ok()
}

impl Record {
    pub(super) fn at(path: PathBuf, id: String) -> Self {
        Self { path, id }
    }

    /// Begin with the conversation in `from`, which stays as it is. Without
    /// one the file is empty.
    pub(super) fn begin(&self, from: Option<&Path>) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = private(OpenOptions::new().write(true).create_new(true)).open(&self.path)?;
        let copied = from.map_or(Ok(()), |from| self.copy(&File::open(from)?, &new));
        if copied.is_err() {
            let _ = std::fs::remove_file(&self.path);
        }
        copied
    }

    fn copy(&self, from: &File, new: &File) -> io::Result<()> {
        let mut new = BufWriter::new(new);
        let start = match from.metadata()?.len() > MAX_COPY {
            true => last_compaction(from)?,
            false => 0,
        };
        let mut from = from;
        from.seek(SeekFrom::Start(start))?;
        let mut lines = BufReader::with_capacity(CHUNK as usize, from);
        let mut line = Vec::new();
        while lines.read_until(b'\n', &mut line)? > 0 {
            // A half line at the end was never read by anybody.
            if line.ends_with(b"\n")
                && let Some(links) = links(&line).filter(|links| !links.is_sidechain)
            {
                match &links.session_id {
                    Some(old) => new.write_all(&renamed(&line, old, &self.id))?,
                    None => new.write_all(&line)?,
                }
            }
            line.clear();
        }
        new.flush()
    }

    /// Say that `agent` goes on from here, unless it did already. Returns what
    /// writes the next lines.
    pub(super) fn hand_to(&self, agent: SessionAgent, cwd: &str) -> io::Result<Talk> {
        let mut end = self.end()?;
        let new = |parent| Talk::new(agent, self.id.clone(), cwd.to_string(), parent);
        // Nobody said a word since the last time: only the new one stays.
        if end.holder != agent
            && let Some(mark) = end.idle_mark.take()
        {
            self.shorten(mark)?;
            end = self.end()?;
        }
        if end.holder == agent {
            return Ok(new(end.uuid));
        }
        let mut talk = new(end.uuid);
        let row = talk.mark(end.holder, &talk::now());
        self.add(&[row])?;
        Ok(talk)
    }

    /// Who went on last.
    pub(super) fn holder(&self) -> io::Result<SessionAgent> {
        Ok(self.end()?.holder)
    }

    pub(super) fn add(&self, rows: &[Value]) -> io::Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let mut text = String::new();
        for row in rows {
            text.push_str(&row.to_string());
            text.push('\n');
        }
        // In one piece: the chat reads along.
        let mut file = private(OpenOptions::new().append(true).create(true)).open(&self.path)?;
        let length = file.metadata()?.len();
        let done = file.write_all(text.as_bytes());
        if done.is_err() {
            // The next try must not go on from half a line.
            let _ = self.shorten(length);
        }
        done
    }

    fn shorten(&self, length: u64) -> io::Result<()> {
        OpenOptions::new()
            .write(true)
            .open(&self.path)?
            .set_len(length)
    }

    fn end(&self) -> io::Result<End> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(End::default()),
            Err(e) => return Err(e),
        };
        let mut end = End::default();
        let mut lines = Backward::new(&file)?;
        let mut has_talk = false;
        while let Some((offset, line)) = lines.next()? {
            // Nearly all lines are about something else: look before parsing.
            let may_be = memchr::memmem::find(&line, b"\"owlroom\"").is_some();
            let mark = may_be
                .then(|| serde_json::from_slice::<Value>(&line).ok())
                .flatten()
                .and_then(|row| marked(&row));
            if end.uuid.is_none()
                && let Ok(row) = serde_json::from_slice::<Value>(&line)
                && chat::is_talk(&row)
            {
                end.uuid = row["uuid"].as_str().map(str::to_string);
            }
            if let Some(agent) = mark {
                end.holder = agent;
                end.idle_mark = (!has_talk).then_some(offset);
                break;
            }
            has_talk = has_talk || is_said(&line);
        }
        Ok(end)
    }
}

/// What the last lines say.
#[derive(Default)]
struct End {
    /// The last line of the conversation.
    uuid: Option<String>,
    holder: SessionAgent,
    /// Where the last mark is, when nothing was said after it.
    idle_mark: Option<u64>,
}

/// Whether a person or an agent said something in this line.
fn is_said(line: &[u8]) -> bool {
    let Ok(row) = serde_json::from_slice::<Value>(line) else {
        return false;
    };
    let kind = row["type"].as_str().unwrap_or_default();
    matches!(kind, "user" | "assistant") && row["isMeta"] != true && row["isSidechain"] != true
}

/// Only the user can read it, as Claude Code writes its own.
pub(super) fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// The line with the id of the new file.
fn renamed(line: &[u8], old: &str, new: &str) -> Vec<u8> {
    let field = |id: &str| format!("\"sessionId\":\"{id}\"").into_bytes();
    let (old, new) = (field(old), field(new));
    match memchr::memmem::find(line, &old) {
        Some(at) => [&line[..at], &new, &line[at + old.len()..]].concat(),
        None => line.to_vec(),
    }
}

/// Where the line of the last compaction begins, or the file.
fn last_compaction(mut file: &File) -> io::Result<u64> {
    file.seek(SeekFrom::Start(0))?;
    let mut lines = BufReader::with_capacity(CHUNK as usize, file);
    let (mut found, mut offset, mut line) = (0, 0, Vec::new());
    loop {
        line.clear();
        let length = lines.read_until(b'\n', &mut line)?;
        if length == 0 {
            return Ok(found);
        }
        let start = &line[..line.len().min(4096)];
        if memchr::memmem::find(start, b"\"compact_boundary\"").is_some()
            && let Ok(row) = serde_json::from_slice::<Value>(&line)
            && row["subtype"] == "compact_boundary"
            && row["isSidechain"] != true
        {
            found = offset;
        }
        offset += length as u64;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::talk::{Line, Said};
    use super::*;

    fn rows(path: &Path) -> Vec<Value> {
        let text = std::fs::read_to_string(path).unwrap();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn claude(uuid: &str, parent: Option<&str>, text: &str) -> String {
        json!({"parentUuid": parent, "isSidechain": false, "type": "user",
            "message": {"role": "user", "content": text}, "uuid": uuid,
            "sessionId": "old", "timestamp": "2026-12-26T07:00:00.000Z"})
        .to_string()
            + "\n"
    }

    fn say(record: &Record, talk: &mut Talk, text: &str) {
        let line = Line {
            said: Said::Text(text.into()),
            at: talk::now(),
        };
        record.add(&talk.take(line)).unwrap();
    }

    #[test]
    fn the_copy_has_the_conversation_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.jsonl");
        let text = [
            "{\"type\":\"mode\",\"sessionId\":\"old\"}\n".to_string(),
            claude("a", None, "says \"sessionId\":\"old\" too"),
            json!({"type": "assistant", "isSidechain": true, "uuid": "s", "sessionId": "old"})
                .to_string()
                + "\n",
            claude("b", Some("a"), "two"),
            "{\"type\":\"last-prompt\",\"leafUuid\":\"b\",\"sessionId\":\"old\"}\n".to_string(),
            "{\"half\":".to_string(),
        ];
        std::fs::write(&old, text.concat()).unwrap();
        let record = Record::at(dir.path().join("deep/new.jsonl"), "new".into());
        record.begin(Some(&old)).unwrap();
        let copied = rows(&record.path);
        assert_eq!(copied.len(), 2);
        assert!(copied.iter().all(|row| row["sessionId"] == "new"));
        assert_eq!(copied[1]["parentUuid"], "a");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), text.concat());
        // Never over one that is there.
        assert!(record.begin(Some(&old)).is_err());
        assert_eq!(rows(&record.path).len(), 2);
    }

    /// The chat takes it for a notice, too, see [`super::super::chain`].
    #[test]
    fn a_notice_at_the_end_is_not_what_the_next_agent_goes_on_from() {
        let dir = tempfile::tempdir().unwrap();
        let record = Record::at(dir.path().join("new.jsonl"), "new".into());
        let notice = |uuid: &str, kind: &str, parent: Option<&str>| {
            json!({"type": kind, "uuid": uuid, "parentUuid": parent}).to_string() + "\n"
        };
        let text = [
            claude("a", None, "one"),
            claude("b", Some("a"), "two"),
            notice("n", "from-the-future", Some("a")),
            notice("m", "system", None),
        ];
        std::fs::write(&record.path, text.concat()).unwrap();
        record.hand_to(SessionAgent::Codex, "/w").unwrap();
        assert_eq!(rows(&record.path)[4]["parentUuid"], "b");
    }

    #[test]
    fn only_the_last_of_several_silent_changes_is_noted() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.jsonl");
        std::fs::write(&old, claude("a", None, "one")).unwrap();
        let record = Record::at(dir.path().join("new.jsonl"), "new".into());
        record.begin(Some(&old)).unwrap();
        let marks = || {
            let rows = rows(&record.path);
            rows.iter().filter_map(marked).collect::<Vec<_>>()
        };
        use SessionAgent::{Antigravity, Claude, Codex};
        // It is Claude's already.
        record.hand_to(Claude, "/w").unwrap();
        assert_eq!(marks(), []);
        record.hand_to(Codex, "/w").unwrap();
        record.hand_to(Antigravity, "/w").unwrap();
        assert_eq!(marks(), [Antigravity]);
        // And back, as if nothing had been.
        record.hand_to(Claude, "/w").unwrap();
        assert_eq!((marks(), rows(&record.path).len()), (vec![], 1));

        let mut talk = record.hand_to(Codex, "/w").unwrap();
        say(&record, &mut talk, "by Codex");
        // Opened again, it goes on without another note.
        let mut talk = record.hand_to(Codex, "/w").unwrap();
        say(&record, &mut talk, "more");
        record.hand_to(Claude, "/w").unwrap();
        assert_eq!(marks(), [Codex, Claude]);
        let all = rows(&record.path);
        for pair in all.windows(2) {
            assert_eq!(pair[1]["parentUuid"], pair[0]["uuid"]);
        }
        assert_eq!(all[0]["uuid"], "a");
    }
}
