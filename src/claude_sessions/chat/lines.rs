//! The lines of a file that Claude is still writing, from either end. Keeps
//! no more than one line in memory, and of a very long one only its place.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};

use serde::Deserialize;

use super::row::{self, Row};

const CHUNK: u64 = 256 * 1024;
/// Of a longer line only its place in the chain is read.
pub(super) const MAX_LINE: u64 = 16 << 20;

/// A line in the file, without its line break.
pub(super) enum Line {
    Text(u64, Vec<u8>),
    /// Too long to read: where it begins, and its length.
    Huge(u64, u64),
}

impl Line {
    pub(super) fn row(&self, file: &File) -> Option<Row> {
        match self {
            Self::Text(offset, bytes) => row::parse(bytes, *offset),
            Self::Huge(offset, length) => skim(file, *offset, *length),
        }
    }

    pub(super) fn offset(&self) -> u64 {
        match self {
            Self::Text(offset, _) | Self::Huge(offset, _) => *offset,
        }
    }

    /// Behind its line break.
    pub(super) fn end(&self) -> u64 {
        match self {
            Self::Text(offset, bytes) => offset + bytes.len() as u64 + 1,
            Self::Huge(offset, length) => offset + length + 1,
        }
    }
}

/// Only the links of a line.
fn skim(mut file: &File, offset: u64, length: u64) -> Option<Row> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Links {
        uuid: String,
        parent_uuid: Option<String>,
        logical_parent_uuid: Option<String>,
        #[serde(default)]
        is_sidechain: bool,
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let links: Links = serde_json::from_reader(BufReader::new(file.take(length))).ok()?;
    (!links.is_sidechain).then(|| Row {
        uuid: links.uuid,
        parent: links.parent_uuid.or(links.logical_parent_uuid),
        ..Row::default()
    })
}

pub(super) fn read_at(mut file: &File, offset: u64, length: usize) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![0; length];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Whether the line called `uuid` is in the last `reach` bytes before `end`.
/// Looks at bytes only, which is far quicker than reading the lines.
pub(in super::super) fn is_written(
    file: &File,
    end: u64,
    reach: u64,
    uuid: &str,
) -> io::Result<bool> {
    let wanted = format!("\"uuid\":\"{uuid}\"");
    let finder = memchr::memmem::Finder::new(&wanted);
    let stop = end.saturating_sub(reach);
    let mut at = end;
    while at > stop {
        let more = CHUNK.min(at - stop);
        at -= more;
        // Also what a boundary between two of these would cut in half.
        let length = (more + wanted.len() as u64).min(end - at);
        if finder.find(&read_at(file, at, length as usize)?).is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn first_break(bytes: &[u8]) -> Option<usize> {
    bytes.iter().position(|b| *b == b'\n')
}

fn last_break(bytes: &[u8]) -> Option<usize> {
    bytes.iter().rposition(|b| *b == b'\n')
}

/// Behind the last complete line.
pub(super) fn complete_end(file: &File) -> io::Result<u64> {
    let mut end = file.metadata()?.len();
    while end > 0 {
        let more = CHUNK.min(end);
        let chunk = read_at(file, end - more, more as usize)?;
        if let Some(at) = last_break(&chunk) {
            return Ok(end - more + at as u64 + 1);
        }
        end -= more;
    }
    Ok(0)
}

/// The lines from `offset` on that are complete. A half line at the end is
/// left for the next time.
pub(super) struct Forward<'a> {
    file: &'a File,
    /// Where the next line begins.
    pub offset: u64,
    end: u64,
    buffer: Vec<u8>,
    /// The part of `buffer` that was handed out.
    used: usize,
}

impl<'a> Forward<'a> {
    pub(super) fn new(file: &'a File, offset: u64, end: u64) -> Self {
        Self {
            file,
            offset,
            end,
            buffer: Vec::new(),
            used: 0,
        }
    }

    pub(super) fn next(&mut self) -> io::Result<Option<Line>> {
        let mut searched = self.used;
        loop {
            if let Some(at) = first_break(&self.buffer[searched..]) {
                let line = self.buffer[self.used..searched + at].to_vec();
                let offset = self.offset;
                self.offset += line.len() as u64 + 1;
                self.used = searched + at + 1;
                return Ok(Some(Line::Text(offset, line)));
            }
            self.buffer.drain(..self.used);
            self.used = 0;
            searched = self.buffer.len();
            let read_to = self.offset + searched as u64;
            if read_to >= self.end {
                return Ok(None);
            }
            if searched as u64 >= MAX_LINE {
                return self.huge(read_to);
            }
            let more = CHUNK.max(searched as u64).min(self.end - read_to);
            let more = read_at(self.file, read_to, more as usize)?;
            self.buffer.extend(more);
        }
    }

    /// Find the end of a line that does not fit.
    fn huge(&mut self, mut at: u64) -> io::Result<Option<Line>> {
        self.buffer = Vec::new();
        while at < self.end {
            let chunk = read_at(self.file, at, CHUNK.min(self.end - at) as usize)?;
            if let Some(found) = first_break(&chunk) {
                let length = at + found as u64 - self.offset;
                let line = Line::Huge(self.offset, length);
                self.offset += length + 1;
                return Ok(Some(line));
            }
            at += chunk.len() as u64;
        }
        Ok(None)
    }
}

/// The lines before `end`, the last one first. `end` is behind a line break.
pub(super) struct Backward<'a> {
    file: &'a File,
    /// Where `buffer` begins.
    start: u64,
    buffer: Vec<u8>,
}

impl<'a> Backward<'a> {
    pub(super) fn new(file: &'a File, end: u64) -> Self {
        Self {
            file,
            start: end,
            buffer: Vec::new(),
        }
    }

    pub(super) fn next(&mut self) -> io::Result<Option<Line>> {
        // `buffer` ends with the break of the line that is wanted.
        let mut unsearched = self.buffer.len().saturating_sub(1);
        loop {
            let found = last_break(&self.buffer[..unsearched]);
            if found.is_some() || (self.start == 0 && !self.buffer.is_empty()) {
                let begin = found.map_or(0, |at| at + 1);
                let mut line = self.buffer.split_off(begin);
                line.pop();
                return Ok(Some(Line::Text(self.start + begin as u64, line)));
            }
            if self.start == 0 {
                return Ok(None);
            }
            let have = self.buffer.len() as u64;
            if have >= MAX_LINE {
                return self.huge();
            }
            let more = CHUNK.max(have).min(self.start);
            self.start -= more;
            let mut chunk = read_at(self.file, self.start, more as usize)?;
            // The first read ends with the break itself.
            unsearched = chunk.len() - usize::from(have == 0);
            chunk.append(&mut self.buffer);
            self.buffer = chunk;
        }
    }

    fn huge(&mut self) -> io::Result<Option<Line>> {
        let end = self.start + self.buffer.len() as u64 - 1;
        self.buffer = Vec::new();
        while self.start > 0 {
            let more = CHUNK.min(self.start);
            self.start -= more;
            let mut chunk = read_at(self.file, self.start, more as usize)?;
            if let Some(at) = last_break(&chunk) {
                let begin = self.start + at as u64 + 1;
                chunk.truncate(at + 1);
                self.buffer = chunk;
                return Ok(Some(Line::Huge(begin, end - begin)));
            }
        }
        Ok(Some(Line::Huge(0, end)))
    }
}
