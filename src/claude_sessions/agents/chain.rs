//! The conversation in a file of Claude Code's, read from its end.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

use serde_json::Value;

use super::super::chat;

pub(super) const CHUNK: u64 = 256 * 1024;

/// Goes from one line to the one that it follows, as the chat does.
pub(super) struct Chain<'a> {
    file: &'a File,
    lines: Backward<'a>,
    /// The line to come. `None`: the last one of the talk.
    wanted: Option<String>,
    /// Where the one that names it begins.
    named_at: u64,
    /// Behind the first line of the talk before that one.
    before: Option<u64>,
    /// `wanted` was looked for, and is there.
    is_there: bool,
    is_over: bool,
}

/// A line of the file that has an id.
pub(super) struct Row {
    pub row: Value,
    /// Else it belongs to an answer that was taken back, or it only is what
    /// one of several tools gave.
    pub on_chain: bool,
}

impl<'a> Chain<'a> {
    pub(super) fn new(file: &'a File) -> io::Result<Self> {
        let lines = Backward::new(file)?;
        Ok(Self {
            named_at: lines.start + lines.buffer.len() as u64,
            file,
            lines,
            wanted: None,
            before: None,
            is_there: false,
            is_over: false,
        })
    }

    pub(super) fn next(&mut self) -> io::Result<Option<Row>> {
        while !self.is_over {
            let line = self.lines.next()?;
            if self.is_missing(line.as_ref().map(|(offset, _)| *offset))? {
                let Some(end) = self.before.take() else {
                    break;
                };
                // Claude Code names lines that it never writes. The talk
                // goes on from the line before.
                self.lines = Backward::before(self.file, end)?;
                (self.wanted, self.named_at, self.is_there) = (None, end, false);
                continue;
            }
            let Some((offset, line)) = line else {
                break;
            };
            let Ok(row) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            let Some(uuid) = row["uuid"].as_str().filter(|_| row["isSidechain"] != true) else {
                continue;
            };
            let on_chain = match &self.wanted {
                Some(wanted) => wanted == uuid,
                None => chat::is_talk(&row),
            };
            if on_chain {
                let parent = row["parentUuid"].as_str();
                let parent = parent.or_else(|| row["logicalParentUuid"].as_str());
                self.wanted = parent.map(str::to_string);
                self.is_over = self.wanted.is_none();
                (self.named_at, self.before, self.is_there) = (offset, None, false);
            } else if self.wanted.is_some() && self.before.is_none() && chat::is_talk(&row) {
                self.before = Some(offset + line.len() as u64);
            }
            return Ok(Some(Row { row, on_chain }));
        }
        Ok(None)
    }

    /// Whether the wanted line is nowhere, having read back to `offset`.
    fn is_missing(&mut self, offset: Option<u64>) -> io::Result<bool> {
        let Some(wanted) = &self.wanted else {
            return Ok(false);
        };
        let gap = self.named_at - offset.unwrap_or(0);
        if offset.is_none() || gap > chat::MAX_GAP {
            return Ok(true);
        }
        if gap <= chat::USUAL_GAP || self.is_there || self.before.is_none() {
            return Ok(false);
        }
        self.is_there = chat::is_written(self.file, self.named_at, chat::MAX_GAP, wanted)?;
        Ok(!self.is_there)
    }
}

/// The complete lines of a file from its end, with where they begin.
pub(super) struct Backward<'a> {
    file: &'a File,
    start: u64,
    /// Ends with the break of the line that comes next.
    buffer: Vec<u8>,
}

impl<'a> Backward<'a> {
    pub(super) fn new(file: &'a File) -> io::Result<Self> {
        Self::before(file, file.metadata()?.len())
    }

    /// The lines that end before `start`.
    fn before(file: &'a File, start: u64) -> io::Result<Self> {
        let mut new = Self {
            file,
            start,
            buffer: Vec::new(),
        };
        // Without the half line at the end.
        while !new.buffer.contains(&b'\n') && new.start > 0 {
            new.more()?;
        }
        let end = memchr::memrchr(b'\n', &new.buffer).map_or(0, |at| at + 1);
        new.buffer.truncate(end);
        Ok(new)
    }

    fn more(&mut self) -> io::Result<()> {
        let length = CHUNK.max(self.buffer.len() as u64).min(self.start);
        self.start -= length;
        let mut bytes = vec![0; length as usize];
        self.file.seek(SeekFrom::Start(self.start))?;
        self.file.read_exact(&mut bytes)?;
        bytes.append(&mut self.buffer);
        self.buffer = bytes;
        Ok(())
    }

    pub(super) fn next(&mut self) -> io::Result<Option<(u64, Vec<u8>)>> {
        loop {
            let Some(last) = self.buffer.len().checked_sub(1) else {
                if self.start == 0 {
                    return Ok(None);
                }
                self.more()?;
                continue;
            };
            let found = memchr::memrchr(b'\n', &self.buffer[..last]);
            if found.is_none() && self.start > 0 {
                self.more()?;
                continue;
            }
            let begin = found.map_or(0, |at| at + 1);
            let line = self.buffer.split_off(begin);
            return Ok(Some((self.start + begin as u64, line)));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(uuid: &str, parent: Option<&str>) -> Value {
        json!({"type": "user", "uuid": uuid, "parentUuid": parent,
            "message": {"role": "user", "content": uuid}})
    }

    fn chain_of(rows: &[Value]) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
        std::fs::write(&path, text).unwrap();
        let file = File::open(&path).unwrap();
        let mut chain = Chain::new(&file).unwrap();
        let mut found = Vec::new();
        while let Some(line) = chain.next().unwrap() {
            if line.on_chain {
                found.push(line.row["uuid"].as_str().unwrap().to_string());
            }
        }
        found
    }

    #[test]
    fn a_notice_is_not_where_the_talk_ends() {
        let mut rows = vec![row("a", None), row("b", Some("a")), row("c", Some("b"))];
        assert_eq!(chain_of(&rows), ["c", "b", "a"]);
        rows.push(json!({"type": "from-the-future", "uuid": "n", "parentUuid": "a"}));
        assert_eq!(chain_of(&rows), ["c", "b", "a"]);
        rows.push(json!({"type": "system", "subtype": "notice", "uuid": "m", "parentUuid": null}));
        assert_eq!(chain_of(&rows), ["c", "b", "a"]);
        // What was taken back is not a part of it.
        rows.push(row("d", Some("a")));
        assert_eq!(chain_of(&rows), ["d", "a"]);
    }

    #[test]
    fn the_talk_goes_on_before_a_line_that_was_never_written() {
        let rows = [
            row("a", None),
            row("b", Some("a")),
            row("d", Some("c")),
            row("e", Some("d")),
        ];
        assert_eq!(chain_of(&rows), ["e", "d", "b", "a"]);
        assert_eq!(chain_of(&[row("d", Some("c"))]), ["d"]);
    }

    #[test]
    fn lines_come_from_the_end_whatever_their_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        let long = "x".repeat(CHUNK as usize * 2 + 7);
        std::fs::write(&path, format!("one\n{long}\n\nlast\nhalf")).unwrap();
        let file = File::open(&path).unwrap();
        let mut lines = Backward::new(&file).unwrap();
        let mut found = Vec::new();
        while let Some((offset, line)) = lines.next().unwrap() {
            found.push((offset, line.len()));
        }
        let after = 4 + long.len() as u64 + 1;
        let expected = [(after + 1, 5), (after, 1), (4, long.len() + 1), (0, 4)];
        assert_eq!(found, expected);
    }
}
