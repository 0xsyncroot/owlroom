//! What is new in a transcript since the last look.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::sync::Arc;

use super::chosen::Chosen;
use super::context::{ContextReport, Told};
use super::lines::{Forward, Line, complete_end, is_written, read_at};
use super::place::{Shown, Transcript};
use super::row::{self, Item, Queue, QueueChange, Row};
use super::transcript::{Link, MAX_GAP, Page, give_up, give_up_before, last_page, page_before};
use super::{ChatEntry, Limit, Place};

/// So many entries, or bytes of them, per look.
const MAX_ENTRIES: usize = 100;
const MAX_BYTES: usize = 1 << 20;
/// So many entries are read to know which tools still run.
const MIN_START: usize = 100;
/// Bytes before the offset that must still be there.
const GUARD: u64 = 64;

pub(super) enum News {
    Entries {
        /// New ones, and older ones that changed.
        entries: Vec<ChatEntry>,
        /// There is more in the file.
        more: bool,
    },
    /// It is another conversation now: rewound, or the file was replaced.
    Other,
}

pub(super) struct Follower {
    of: Shown,
    /// Behind the last line that was read.
    offset: u64,
    guard: Vec<u8>,
    /// The last line with something to see.
    tip: Option<String>,
    /// The parents of the lines after it.
    after_tip: HashMap<String, Option<String>>,
    /// Tools that have not answered yet, by call.
    running: Vec<(String, ChatEntry)>,
    pub queue: Queue,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub chosen: Chosen,
    /// See [`Row::used`].
    pub used: Option<u64>,
    pub told: Option<Told>,
    /// The newest one, whatever was told after it.
    pub report: Option<Arc<ContextReport>>,
    pub place: Option<(Place, i64)>,
    pub limit: Option<Limit>,
    /// The last look failed halfway: what is known here is half of it, too.
    broken: bool,
}

/// See [`page_before`].
pub(super) fn before(path: &Transcript, entry: &str, limit: usize) -> io::Result<Option<Page>> {
    match path.open()? {
        Some(file) => page_before(&file, entry, limit),
        None => Ok(None),
    }
}

impl Follower {
    /// Start at the end of `path`, with the page that ends there.
    pub(super) fn start(of: impl Into<Shown>, limit: usize) -> io::Result<(Self, Page)> {
        let mut new = Self {
            of: of.into(),
            offset: 0,
            guard: Vec::new(),
            tip: None,
            after_tip: HashMap::new(),
            running: Vec::new(),
            queue: Queue::default(),
            model: None,
            effort: None,
            chosen: Chosen::default(),
            used: None,
            told: None,
            report: None,
            place: None,
            limit: None,
            broken: false,
        };
        let Some(file) = new.of.path.open()? else {
            return Ok((new, Page::default()));
        };
        let end = new.of.end(complete_end(&file)?);
        new.move_to(&file, end)?;
        let mut page = last_page(&file, new.offset, limit.max(MIN_START))?;
        for link in std::mem::take(&mut page.links) {
            new.link(link);
        }
        for change in std::mem::take(&mut page.queue) {
            new.queue.apply(change);
        }
        for (call, id) in &page.running {
            let entry = page.entries.iter().find(|entry| entry.id == *id);
            new.running
                .extend(entry.map(|entry| (call.clone(), entry.clone())));
        }
        new.model = page.model.clone();
        new.effort = page.effort.clone();
        new.chosen = std::mem::take(&mut page.chosen);
        new.used = page.used;
        new.told = page.told.take();
        new.report = page.report.take();
        new.place = page.place.take();
        new.limit = page.limit.flatten();
        page.shorten(limit);
        Ok((new, page))
    }

    pub(super) fn of(&self) -> &Shown {
        &self.of
    }

    pub(super) fn path(&self) -> &Transcript {
        &self.of.path
    }

    /// The last entries, up to what was read so far.
    pub(super) fn page(&self, limit: usize) -> io::Result<Page> {
        match self.of.path.open()? {
            Some(file) if self.offset > 0 => last_page(&file, self.offset, limit),
            _ => Ok(Page::default()),
        }
    }

    fn move_to(&mut self, file: &File, offset: u64) -> io::Result<()> {
        let guard = offset.min(GUARD);
        self.guard = read_at(file, offset - guard, guard as usize)?;
        self.offset = offset;
        Ok(())
    }

    /// Whether the part that was read is still the same.
    fn is_the_same(&self, file: &File) -> bool {
        let guard = self.guard.len();
        read_at(file, self.offset - guard as u64, guard).is_ok_and(|now| now == self.guard)
    }

    pub(super) fn look(&mut self) -> io::Result<News> {
        if self.broken {
            return Ok(News::Other);
        }
        // A file that is replaced may be gone for a moment.
        let Some(file) = self.of.path.open()? else {
            return Ok(News::Entries {
                entries: Vec::new(),
                more: false,
            });
        };
        if !self.is_the_same(&file) {
            return Ok(News::Other);
        }
        let end = self.of.end(file.metadata()?.len());
        self.read_on(&file, end)
    }

    /// Everything up to `end`.
    pub(super) fn read_on(&mut self, file: &File, end: u64) -> io::Result<News> {
        let mut entries = Vec::new();
        let mut lines = Forward::new(file, self.offset, end);
        let mut bytes = 0;
        let more = loop {
            if entries.len() >= MAX_ENTRIES || bytes >= MAX_BYTES {
                break true;
            }
            let line = match lines.next() {
                Ok(Some(line)) => line,
                Ok(None) => break false,
                Err(e) => {
                    self.broken = lines.offset != self.offset;
                    return Err(e);
                }
            };
            let Some(row) = line.row(file) else {
                if let Line::Text(_, text) = &line
                    && let Some(change) = row::parse_queue(text)
                {
                    self.queue.apply(change);
                }
                continue;
            };
            if row.starts_turn && !self.leads_to_tip(row.parent.as_deref()) {
                // One that Claude Code never wrote takes nothing back.
                let parent = row.parent.as_deref();
                let is_there = |uuid| is_written(file, line.offset(), MAX_GAP, uuid);
                if parent.map_or(Ok(true), is_there)? {
                    return Ok(News::Other);
                }
            }
            let known = entries.len();
            self.add(row, &mut entries);
            bytes += entries[known..].iter().map(ChatEntry::size).sum::<usize>();
        };
        let offset = lines.offset;
        if offset != self.offset {
            self.broken = true;
            self.move_to(file, offset)?;
            self.broken = false;
        }
        Ok(News::Entries { entries, more })
    }

    /// Claude has ended, or this is what an earlier one began before
    /// `before_ms`: nothing answers these tools any more. Returns them.
    pub(super) fn give_up_before(&mut self, before_ms: i64) -> Vec<ChatEntry> {
        let gone = |(_, entry): &mut (String, ChatEntry)| entry.at_ms < before_ms;
        let gone = self.running.extract_if(.., gone);
        let mut gone: Vec<_> = gone.map(|(_, entry)| entry).collect();
        give_up_before(&mut gone, before_ms);
        gone
    }

    fn add(&mut self, mut row: Row, entries: &mut Vec<ChatEntry>) {
        for words in std::mem::take(&mut row.given) {
            self.queue.apply(QueueChange::Given(words));
        }
        self.link(Link {
            visible: row.items.iter().any(|i| !matches!(i, Item::Result(_))),
            uuid: row.uuid,
            parent: row.parent,
        });
        if row.handed_over {
            (self.model, self.effort, self.limit) = (None, None, None);
            self.chosen = Chosen::default();
            (self.used, self.told, self.report) = (None, None, None);
        }
        self.limit = row.limit.unwrap_or(self.limit);
        self.model = row.model.or(self.model.take());
        self.effort = row.effort.or(self.effort.take());
        self.chosen = std::mem::take(&mut self.chosen).then(row.chosen);
        self.used = row.used.or(self.used);
        let report = row.told.as_ref().and_then(Told::report).cloned();
        self.report = report.or(self.report.take());
        self.told = row.told.or(self.told.take());
        self.place = row.place.or(self.place.take());
        let mut new = Vec::new();
        for item in row.items {
            match item {
                Item::Entry(entry) => new.push(entry),
                Item::Tool { call, entry } => {
                    self.running.push((call, entry.clone()));
                    new.push(entry);
                }
                Item::Result(result) => {
                    let at = self.running.iter().position(|(c, _)| *c == result.call);
                    if let Some(at) = at {
                        let (_, mut entry) = self.running.remove(at);
                        result.complete(&mut entry);
                        new.push(entry);
                    }
                }
            }
        }
        if row.ends_tools {
            for (_, mut entry) in self.running.drain(..) {
                give_up(&mut entry);
                entries.push(entry);
            }
        }
        entries.append(&mut new);
    }

    fn link(&mut self, link: Link) {
        if link.visible {
            self.after_tip.clear();
            self.tip = Some(link.uuid);
        } else {
            self.after_tip.insert(link.uuid, link.parent);
        }
    }

    /// Whether something new after `parent` still follows what is shown.
    fn leads_to_tip(&self, parent: Option<&str>) -> bool {
        let Some(tip) = self.tip.as_deref() else {
            return true;
        };
        let mut at = parent;
        for _ in 0..=self.after_tip.len() {
            match at {
                Some(uuid) if uuid == tip => return true,
                Some(uuid) => at = self.after_tip.get(uuid).and_then(Option::as_deref),
                None => return false,
            }
        }
        false
    }
}
