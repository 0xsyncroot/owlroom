//! Pages of Claude's transcript.
//!
//! The file may be very large and keeps the lines of conversations that were
//! rewound. Every line names the one before it. What the chat shows is the
//! chain that ends in the newest line, so a page is read from its end and
//! follows that chain back.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::sync::Arc;

use super::chosen::Chosen;
use super::context::{ContextReport, Told};
use super::lines::{Backward, Forward, Line, complete_end, is_written, read_at};
use super::row::{self, Item, QueueChange, Row, ToolResult};
use super::{Body, ChatEntry, Limit, Place, ToolStatus};

/// A page may end early when its entries are this large together.
const MAX_PAGE_BYTES: usize = 2 << 20;
/// How far behind a page to look for the results of its tools.
const MAX_LOOK_AHEAD: u64 = 32 << 20;
/// How far to look for the next line of the chain.
pub(in super::super) const MAX_GAP: u64 = 64 << 20;
/// Nearly always it is closer than this. If not, it may not be there at all.
pub(in super::super) const USUAL_GAP: u64 = 1 << 20;

/// Where a line is in the chain.
pub(super) struct Link {
    pub uuid: String,
    pub parent: Option<String>,
    pub visible: bool,
}

#[derive(Default)]
pub(super) struct Page {
    /// Oldest first.
    pub entries: Vec<ChatEntry>,
    pub has_more: bool,
    /// Tools without a result: the call and the entry's id.
    pub running: Vec<(String, String)>,
    /// Oldest first.
    pub links: Vec<Link>,
    /// Oldest first.
    pub queue: Vec<QueueChange>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub chosen: Chosen,
    pub used: Option<u64>,
    pub told: Option<Told>,
    pub report: Option<Arc<ContextReport>>,
    pub place: Option<(Place, i64)>,
    pub limit: Option<Option<Limit>>,
    /// What stands before this was said by another agent.
    handed_over: bool,
}

impl Page {
    fn entry(&mut self, id: &str) -> Option<&mut ChatEntry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    /// Only the last `limit` entries.
    pub(super) fn shorten(&mut self, limit: usize) {
        let extra = self.entries.len().saturating_sub(limit);
        self.entries.drain(..extra);
        self.has_more |= extra > 0;
    }
}

/// Nothing will answer this tool any more.
pub(super) fn give_up(entry: &mut ChatEntry) {
    if let Body::Tool { status, .. } = &mut entry.body {
        *status = ToolStatus::Failed;
    }
}

/// The same for all that began before `before_ms`: the Claude that ran them
/// has ended.
pub(super) fn give_up_before(entries: &mut [ChatEntry], before_ms: i64) {
    for entry in entries {
        if entry.at_ms < before_ms && is_running(entry) {
            give_up(entry);
        }
    }
}

pub(super) fn is_running(entry: &ChatEntry) -> bool {
    let running = ToolStatus::Running;
    matches!(&entry.body, Body::Tool { status, .. } if *status == running)
}

/// The last `limit` entries of the conversation that ends before `end`.
pub(super) fn last_page(file: &File, end: u64, limit: usize) -> io::Result<Page> {
    Walk::new(limit).back(file, end, None)
}

/// The complete line that begins at `offset`.
pub(super) fn line_at(file: &File, offset: u64) -> io::Result<Option<Line>> {
    let end = complete_end(file)?;
    if offset >= end || (offset > 0 && read_at(file, offset - 1, 1)? != b"\n") {
        return Ok(None);
    }
    Forward::new(file, offset, end).next()
}

/// The `limit` entries before the entry `before`. `None` when the file no
/// longer has it.
pub(super) fn page_before(file: &File, before: &str, limit: usize) -> io::Result<Option<Page>> {
    let Some((offset, n, uuid)) = row::read_id(before) else {
        return Ok(None);
    };
    let row = line_at(file, offset)?.and_then(|line| line.row(file));
    let Some(mut row) = row.filter(|row| row.uuid == uuid) else {
        return Ok(None);
    };
    row.items.truncate(n);
    let mut page = Walk::new(limit).back(file, offset, Some((offset, row)))?;

    // A tool may have answered further down.
    let stop = offset.saturating_add(MAX_LOOK_AHEAD);
    let (mut over, mut ahead) = (false, Forward::new(file, offset, complete_end(file)?));
    while !page.running.is_empty() && !over && ahead.offset < stop {
        let Some(line) = ahead.next()? else { break };
        let Some(row) = line.row(file) else { continue };
        over |= row.ends_tools;
        for item in row.items {
            if let Item::Result(result) = item
                && let Some(at) = page.running.iter().position(|(c, _)| *c == result.call)
            {
                let (_, id) = page.running.swap_remove(at);
                if let Some(entry) = page.entry(&id) {
                    result.complete(entry);
                }
            }
        }
    }
    if over {
        for (_, id) in std::mem::take(&mut page.running) {
            if let Some(entry) = page.entry(&id) {
                give_up(entry);
            }
        }
    }
    Ok(Some(page))
}

/// Follows the chain back.
struct Walk {
    limit: usize,
    /// Everything in it is newest first until the end.
    page: Page,
    rows: Vec<(u64, Vec<ChatEntry>)>,
    count: usize,
    bytes: usize,
    results: HashMap<String, ToolResult>,
    /// Something later than this line ended the turn.
    over: bool,
    /// The answer the chain is in. Its other lines belong to the chain, too:
    /// with several tools at once only one of them leads on.
    message_id: Option<String>,
    /// Lines of one answer that the chain has not reached yet.
    held: (String, Vec<(u64, Row)>),
}

impl Walk {
    fn new(limit: usize) -> Self {
        Self {
            limit: limit.max(1),
            page: Page::default(),
            rows: Vec::new(),
            count: 0,
            bytes: 0,
            results: HashMap::new(),
            over: false,
            message_id: None,
            held: Default::default(),
        }
    }

    fn is_full(&self) -> bool {
        self.count > self.limit || (self.count > 1 && self.bytes > MAX_PAGE_BYTES)
    }

    fn back(mut self, file: &File, end: u64, from: Option<(u64, Row)>) -> io::Result<Page> {
        // `None`: still looking for the newest line.
        let mut wanted: Option<Option<String>> = None;
        let mut found_at = end;
        if let Some((offset, row)) = from {
            wanted = Some(row.parent.clone());
            self.message_id = row.message_id.clone();
            self.take(offset, row);
        }
        let mut lines = Backward::new(file, end);
        // Claude Code names lines that it never writes, mostly where it
        // compacts. The conversation then goes on from the line before.
        let mut line_before: Option<(u64, String)> = None;
        let mut is_there = false;
        let mut queue_from = end;
        while wanted != Some(None) && !self.is_full() {
            let line = lines.next()?;
            let offset = line.as_ref().map(Line::offset);
            let gap = found_at - offset.unwrap_or(0);
            let is_missing = match &wanted {
                Some(Some(_)) if offset.is_none() || gap > MAX_GAP => true,
                Some(Some(uuid)) if gap > USUAL_GAP && !is_there && line_before.is_some() => {
                    is_there = is_written(file, found_at, MAX_GAP, uuid)?;
                    !is_there
                }
                _ => false,
            };
            if is_missing {
                let Some((end, uuid)) = line_before.take() else {
                    break;
                };
                wanted = Some(Some(uuid));
                (found_at, is_there) = (end, true);
                self.held = Default::default();
                lines = Backward::new(file, end);
                continue;
            }
            let (Some(line), Some(offset)) = (line, offset) else {
                break;
            };
            if gap > MAX_GAP {
                break;
            }
            let Some(mut row) = line.row(file) else {
                if let Line::Text(_, text) = &line
                    && offset < queue_from
                {
                    queue_from = offset;
                    self.page.queue.extend(row::parse_queue(text));
                }
                continue;
            };
            if !row.given.is_empty() && offset < queue_from {
                queue_from = offset;
                // The last one first, as all here.
                let given = std::mem::take(&mut row.given).into_iter().rev();
                self.page.queue.extend(given.map(QueueChange::Given));
            }
            self.collect_results(&mut row);
            let is_talk = row.is_talk();
            let on_chain = match &wanted {
                None => is_talk,
                Some(wanted) => wanted.as_ref() == Some(&row.uuid),
            };
            if is_talk && !on_chain && line_before.is_none() {
                line_before = Some((line.end(), row.uuid.clone()));
            }
            if on_chain {
                (line_before, is_there) = (None, false);
                wanted = Some(row.parent.clone());
                found_at = offset;
                if row.message_id.is_some() {
                    self.message_id = row.message_id.clone();
                }
                self.take_held(&row);
                self.take(offset, row);
            } else if wanted.is_none() {
                // The next line may go on from here.
                self.page.links.push(Link {
                    uuid: row.uuid,
                    parent: row.parent,
                    visible: false,
                });
            } else if let Some(id) = row.message_id.clone() {
                if self.message_id.as_ref() == Some(&id) {
                    self.take(offset, row);
                } else {
                    if self.held.0 != id {
                        self.held = (id, Vec::new());
                    }
                    self.held.1.push((offset, row));
                }
            }
        }
        Ok(self.finish())
    }

    fn collect_results(&mut self, row: &mut Row) {
        let is_result = |item: &mut Item| matches!(item, Item::Result(_));
        for item in row.items.extract_if(.., is_result) {
            if let Item::Result(result) = item {
                self.results.entry(result.call.clone()).or_insert(result);
            }
        }
    }

    fn take_held(&mut self, row: &Row) {
        if row.message_id.as_ref() == Some(&self.held.0) {
            for (offset, row) in std::mem::take(&mut self.held.1) {
                self.take(offset, row);
            }
        }
    }

    fn take(&mut self, offset: u64, row: Row) {
        self.page.links.push(Link {
            uuid: row.uuid,
            parent: row.parent,
            visible: !row.items.is_empty(),
        });
        if !self.page.handed_over {
            self.page.model = self.page.model.take().or(row.model);
            self.page.effort = self.page.effort.take().or(row.effort);
            let newer = std::mem::take(&mut self.page.chosen);
            self.page.chosen = row.chosen.then(newer);
            self.page.used = self.page.used.or(row.used);
            let report = row.told.as_ref().and_then(Told::report).cloned();
            self.page.report = self.page.report.take().or(report);
            self.page.told = self.page.told.take().or(row.told);
            self.page.limit = self.page.limit.or(row.limit);
        }
        self.page.handed_over |= row.handed_over;
        self.page.place = self.page.place.take().or(row.place);
        let mut entries = Vec::new();
        for item in row.items {
            match item {
                Item::Entry(entry) => entries.push(entry),
                Item::Tool { call, mut entry } => {
                    match self.results.remove(&call) {
                        Some(result) => result.complete(&mut entry),
                        None if self.over => give_up(&mut entry),
                        None => self.page.running.push((call, entry.id.clone())),
                    }
                    entries.push(entry);
                }
                Item::Result(_) => {}
            }
        }
        self.over |= row.ends_tools;
        self.count += entries.len();
        self.bytes += entries.iter().map(ChatEntry::size).sum::<usize>();
        if !entries.is_empty() {
            self.rows.push((offset, entries));
        }
    }

    fn finish(mut self) -> Page {
        let full = self.is_full();
        self.rows.sort_by_key(|(offset, _)| *offset);
        let mut entries: Vec<_> = self.rows.into_iter().flat_map(|(_, e)| e).collect();
        if full {
            // At least one was read too many, to know that there is one.
            let extra = entries.len().saturating_sub(self.limit).max(1);
            entries.drain(..extra);
        }
        let mut page = self.page;
        page.running
            .retain(|(_, id)| entries.iter().any(|entry| entry.id == *id));
        page.links.reverse();
        page.queue.reverse();
        page.entries = entries;
        page.has_more = full;
        page
    }
}
