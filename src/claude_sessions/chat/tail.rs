//! Every new line of a transcript, once and in order.

use std::fs::File;
use std::io;

use serde_json::Value;

use super::lines::{Forward, Line, complete_end, read_at};
use super::place::Shown;
use super::row::{self, Row};

/// Bytes before the offset that must still be there.
const GUARD: u64 = 64;

pub(super) struct Tail {
    of: Shown,
    /// Behind the last line that was read.
    offset: u64,
    guard: Vec<u8>,
    /// The last look failed halfway: some lines were handed out already.
    broken: bool,
}

impl Tail {
    pub(super) fn new(of: Shown) -> Self {
        Self {
            of,
            offset: 0,
            guard: Vec::new(),
            broken: false,
        }
    }

    /// Begin at a line in the last `bytes` of the file.
    pub(super) fn near_end(of: Shown, bytes: u64) -> io::Result<Self> {
        let mut tail = Self::new(of);
        if let Some(file) = tail.of.path.open()? {
            let end = tail.end(&file)?;
            if end > bytes {
                let mut lines = Forward::new(&file, end - bytes, end);
                // Most likely this is the rest of one.
                lines.next()?;
                tail.move_to(&file, lines.offset)?;
            }
        }
        Ok(tail)
    }

    pub(super) fn of(&self) -> &Shown {
        &self.of
    }

    fn end(&self, file: &File) -> io::Result<u64> {
        Ok(self.of.end(complete_end(file)?))
    }

    fn move_to(&mut self, file: &File, offset: u64) -> io::Result<()> {
        let guard = offset.min(GUARD);
        self.guard = read_at(file, offset - guard, guard as usize)?;
        self.offset = offset;
        Ok(())
    }

    /// Hand the new lines to `each`. `Ok(false)` when the file is another one
    /// now, so that all that was read counts no more.
    pub(super) fn read(&mut self, mut each: impl FnMut(&File, &Line)) -> io::Result<bool> {
        if self.broken {
            return Ok(false);
        }
        // A file that is replaced may be gone for a moment.
        let Some(file) = self.of.path.open()? else {
            return Ok(true);
        };
        let guard = self.guard.len();
        let before = read_at(&file, self.offset - guard as u64, guard);
        if !before.is_ok_and(|now| now == self.guard) {
            return Ok(false);
        }
        let end = self.of.end(file.metadata()?.len());
        if end <= self.offset {
            return Ok(true);
        }
        let mut lines = Forward::new(&file, self.offset, end);
        self.broken = true;
        while let Some(line) = lines.next()? {
            each(&file, &line);
        }
        let offset = lines.offset;
        self.move_to(&file, offset)?;
        self.broken = false;
        Ok(true)
    }
}

/// What Claude notes for itself, which may be large.
const NOT_READ: &[u8] = b"{\"type\":\"api-request-";

/// A line with everything in it, and the same as the chat reads it. The first
/// is null for a line that is too long.
pub(super) fn open_line(file: &File, line: &Line) -> Option<(Value, Option<Row>)> {
    match line {
        Line::Text(_, bytes) if bytes.starts_with(NOT_READ) => None,
        Line::Text(offset, bytes) => {
            let value = serde_json::from_slice(bytes).ok()?;
            let row = row::read(&value, *offset);
            Some((value, row))
        }
        Line::Huge(..) => Some((Value::Null, line.row(file))),
    }
}
