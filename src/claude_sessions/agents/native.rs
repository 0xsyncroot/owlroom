//! The file that Codex or Antigravity keeps of its own conversation, read
//! from where we were.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::record::Record;
use super::talk::{self, Line};
use super::{SessionAgent, antigravity, codex};
use crate::agent::acp::split_level_suffix;
use crate::db::Database;

/// At most so much at once.
const PIECE: u64 = 8 << 20;

#[derive(Clone)]
enum Reader {
    Codex(codex::Reader),
    Antigravity(antigravity::Reader),
}

#[derive(Clone)]
pub(super) struct Native {
    pub path: PathBuf,
    /// How much of it was read. Ends with a whole line.
    pub read_to: u64,
    reader: Reader,
}

impl Native {
    /// `None` for Claude, whose file is the conversation itself.
    pub(super) fn of(agent: SessionAgent, path: PathBuf, read_to: u64) -> Option<Self> {
        let reader = match agent {
            SessionAgent::Claude => return None,
            SessionAgent::Codex => Reader::Codex(Default::default()),
            SessionAgent::Antigravity => Reader::Antigravity(Default::default()),
        };
        Some(Self {
            path,
            read_to,
            reader,
        })
    }

    pub(super) fn model(&self) -> Option<&str> {
        let model = match &self.reader {
            Reader::Codex(reader) => &reader.model,
            Reader::Antigravity(reader) => &reader.model,
        };
        model.as_deref()
    }

    /// The model in use as a person would choose it, and how much it thinks.
    pub(super) fn choice(&self) -> Option<(&str, Option<&str>)> {
        let model = self.model()?;
        match &self.reader {
            Reader::Codex(reader) => Some((model, reader.effort.as_deref())),
            // It has a model for each level.
            Reader::Antigravity(_) => Some(match split_level_suffix(model) {
                Some((model, level)) => (model, Some(level)),
                None => (model, None),
            }),
        }
    }

    /// What was said since the last time. May block.
    pub(super) fn read_on(&mut self) -> io::Result<Vec<Line>> {
        let mut said = Vec::new();
        while let Some(text) = self.next_piece()? {
            for row in text.split(|b| *b == b'\n') {
                let Ok(row) = serde_json::from_slice(row) else {
                    continue;
                };
                said.extend(match &mut self.reader {
                    Reader::Codex(reader) => reader.read(&row),
                    Reader::Antigravity(reader) => reader.read(&row),
                });
            }
        }
        Ok(said)
    }

    fn next_piece(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let length = file.metadata()?.len();
        if length <= self.read_to {
            return Ok(None);
        }
        file.seek(SeekFrom::Start(self.read_to))?;
        let mut text = Vec::new();
        file.by_ref().take(PIECE).read_to_end(&mut text)?;
        while memchr::memrchr(b'\n', &text).is_none() {
            // One long line, or one that is still being written.
            if file.by_ref().take(PIECE).read_to_end(&mut text)? == 0 {
                return Ok(None);
            }
        }
        let end = memchr::memrchr(b'\n', &text).map_or(0, |at| at + 1);
        text.truncate(end);
        self.read_to += end as u64;
        Ok(Some(text))
    }
}

/// The app may have ended before it could write down all that an agent said.
/// May block.
pub(super) fn catch_up(
    db: &Database,
    id: &str,
    record: &Record,
    folder: &str,
) -> Result<(), String> {
    let text = |e: &dyn std::fmt::Display| e.to_string();
    let holder = record.holder().map_err(|e| text(&e))?;
    let known = db.session_agents(id).map_err(|e| text(&e))?;
    let Some(row) = known.into_iter().find(|row| row.agent == holder.id()) else {
        return Ok(());
    };
    let (Some(conversation), Some(path)) = (row.conversation_id, row.transcript_path) else {
        return Ok(());
    };
    let Some(mut native) = Native::of(holder, Path::new(&path).into(), row.read_to) else {
        return Ok(());
    };
    let said = native.read_on().map_err(|e| text(&e))?;
    if native.read_to == row.read_to {
        return Ok(());
    }
    let mut talk = record.hand_to(holder, folder).map_err(|e| text(&e))?;
    talk.model = native.model().map(str::to_string);
    let mut rows: Vec<_> = said.into_iter().flat_map(|line| talk.take(line)).collect();
    rows.extend(talk.close(&talk::now()));
    record.add(&rows).map_err(|e| text(&e))?;
    let place = (Some(&*path), native.read_to);
    db.save_agent_conversation(id, holder.id(), &conversation, place)
        .map_err(|e| text(&e))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::super::talk::Said;
    use super::*;

    #[test]
    fn a_half_line_waits_for_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rollout.jsonl");
        let row = |text: &str| {
            let said = serde_json::json!({"type": "agent_message", "message": text});
            serde_json::json!({"type": "event_msg", "payload": said}).to_string()
        };
        let mut native = Native::of(SessionAgent::Codex, path.clone(), 0).unwrap();
        assert_eq!(native.read_on().unwrap(), []);
        let (first, second) = (row("one"), row("two"));
        let (begin, end) = second.split_at(20);
        std::fs::write(&path, format!("{first}\n{begin}")).unwrap();
        let mut said = || {
            let said = native.read_on().unwrap().into_iter();
            let texts = said.filter_map(|line| match line.said {
                Said::Text(text) => Some(text),
                _ => None,
            });
            texts.collect::<Vec<_>>()
        };
        assert_eq!(said(), ["one"]);
        assert!(said().is_empty());
        let mut file = File::options().append(true).open(&path).unwrap();
        file.write_all(format!("{end}\n").as_bytes()).unwrap();
        assert_eq!(said(), ["two"]);
        assert_eq!(native.read_to, std::fs::metadata(&path).unwrap().len());
    }
}
