//! Going back to an earlier point of a conversation. Claude writes nothing
//! down when it does so: the transcript shows it only once the next message
//! goes on from there. Until then the chat has to leave out the rest itself.

use std::fs::File;
use std::io;

use serde::Serialize;
use serde_json::Value;

use super::super::ClaudeHost;
use super::super::manager::lock;
use super::lines::{Backward, Forward, Line, complete_end};
use super::place::{Shown, Transcript};
use super::row;
use super::state::{Chat, Chats};
use super::transcript::{Page, last_page, line_at, page_before};
use super::{Body, ChatEntry, NoteKind};

/// So many are offered. The ones before are in Claude's own list.
const MAX_POINTS: usize = 50;
/// How many entries are read at once.
const PAGE: usize = 400;

/// A message that Claude can go back to: it stands in front of it then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Point {
    /// The one of its entry in the chat.
    pub id: String,
    pub text: String,
    pub at_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Points {
    /// The newest first.
    pub found: Vec<Point>,
    /// There are older ones, which only Claude's own list has.
    pub has_more: bool,
}

/// The conversation up to where Claude went back.
#[derive(Debug, Clone)]
pub(super) struct Rewound {
    shown: Shown,
    /// Nothing that was written before it says that the talk goes on.
    read_to: u64,
}

impl Rewound {
    fn new(path: Transcript, point: &str, read_to: u64) -> io::Result<Option<Self>> {
        let Some(file) = path.open()? else {
            return Ok(None);
        };
        let until = end_before(&file, point)?;
        Ok(until.map(|until| Self {
            shown: Shown {
                path,
                until: Some(until),
            },
            read_to,
        }))
    }

    /// Whether the conversation went on since. A file that can't be read
    /// says nothing about that, so all of it counts again.
    fn is_over(&mut self) -> bool {
        self.goes_on().unwrap_or(true)
    }

    fn goes_on(&mut self) -> io::Result<bool> {
        let Some(file) = self.shown.path.open()? else {
            return Ok(true);
        };
        if file.metadata()?.len() == self.read_to {
            return Ok(false);
        }
        let mut lines = Forward::new(&file, self.read_to, complete_end(&file)?);
        while let Some(line) = lines.next()? {
            if line.row(&file).is_some_and(|row| row.is_talk()) {
                return Ok(true);
            }
        }
        self.read_to = lines.offset;
        Ok(false)
    }
}

/// Where the line ends that the message `point` answers. What Claude wrote
/// after that one belongs to something it had gone back from already.
fn end_before(file: &File, point: &str) -> io::Result<Option<u64>> {
    let Some((offset, _, uuid)) = row::read_id(point) else {
        return Ok(None);
    };
    let row = line_at(file, offset)?.and_then(|line| line.row(file));
    let Some(row) = row.filter(|row| row.uuid == uuid) else {
        return Ok(None);
    };
    let Some(parent) = row.parent else {
        return Ok(Some(0));
    };
    let mut lines = Backward::new(file, offset);
    while let Some(line) = lines.next()? {
        if line.row(file).is_some_and(|row| row.uuid == parent) {
            return Ok(Some(line.end()));
        }
    }
    // Claude Code names lines that it never writes.
    Ok(Some(offset))
}

/// What a person wrote while Claude had nothing to do: Claude's list has only
/// those. A message that came in the middle of a turn is an attachment.
fn is_point(file: &File, entry: &ChatEntry) -> bool {
    let Some((offset, ..)) = row::read_id(&entry.id) else {
        return false;
    };
    let Ok(Some(Line::Text(_, text))) = line_at(file, offset) else {
        return false;
    };
    serde_json::from_slice::<Value>(&text).is_ok_and(|line| line["type"] == "user")
}

fn points_in(file: &File, end: u64) -> io::Result<Points> {
    let mut points = Points::default();
    let mut page: Page = last_page(file, end, PAGE)?;
    loop {
        for entry in page.entries.iter().rev() {
            match &entry.body {
                // It has forgotten what was before.
                Body::Note {
                    note: NoteKind::Compacted,
                    ..
                } => return Ok(points),
                Body::Prompt { text, .. } if !text.trim().is_empty() && is_point(file, entry) => {
                    if points.found.len() == MAX_POINTS {
                        points.has_more = true;
                        return Ok(points);
                    }
                    points.found.push(Point {
                        id: entry.id.clone(),
                        text: text.clone(),
                        at_ms: entry.at_ms,
                    });
                }
                _ => {}
            }
        }
        let Some(first) = page.entries.first().filter(|_| page.has_more) else {
            return Ok(points);
        };
        match page_before(file, &first.id, PAGE)? {
            Some(before) => page = before,
            None => return Ok(points),
        }
    }
}

impl Chat {
    /// `path`, without what Claude went back from. May block.
    pub(super) fn without_rewound(&self, path: Transcript) -> Shown {
        let rewound = lock(&self.state)
            .run
            .as_ref()
            .and_then(|run| run.rewound.clone());
        let Some(mut rewound) = rewound else {
            return path.into();
        };
        let is_over = rewound.shown.path != path || rewound.is_over();
        let shown = rewound.shown.clone();
        if let Some(run) = &mut lock(&self.state).run
            && run.rewound.as_ref().is_some_and(|now| now.shown == shown)
        {
            run.rewound = (!is_over).then_some(rewound);
        }
        match is_over {
            true => path.into(),
            false => shown,
        }
    }
}

impl Chats {
    /// Where the conversation of a session can go back to. May block.
    pub(in super::super) fn points(
        &self,
        host: &dyn ClaudeHost,
        id: &str,
    ) -> Result<Points, String> {
        let look = |shown: Shown| {
            let Some(file) = shown.path.open()? else {
                return Ok(Points::default());
            };
            let end = shown.end(complete_end(&file)?);
            points_in(&file, end)
        };
        let shown = self.of(id).shown(host)?;
        let points: Option<io::Result<Points>> = shown.map(look);
        points
            .transpose()
            .map_err(|e| e.to_string())
            .map(Option::unwrap_or_default)
    }

    /// How long the transcript of `id` is now. May block.
    pub(in super::super) fn written_to(&self, id: &str) -> Option<u64> {
        let file = self.path(id)?.open().ok()??;
        complete_end(&file).ok()
    }

    /// Claude went back to before `point`. The transcript was as long as
    /// `read_to` then. May block.
    pub(in super::super) fn went_back(&self, id: &str, point: &str, read_to: u64) {
        let (Some(chat), Some(path)) = (self.get(id), self.path(id)) else {
            return;
        };
        let rewound = Rewound::new(path, point, read_to);
        if let Some(run) = &mut lock(&chat.state).run {
            run.rewound = rewound.ok().flatten();
        }
        chat.wake.notify_one();
    }
}

#[cfg(test)]
#[path = "rewound_tests.rs"]
mod tests;
