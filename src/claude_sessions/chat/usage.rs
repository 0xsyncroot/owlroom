//! What each message of Claude used, from the transcript of a conversation
//! and those of its subagents.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Deserialize;

use super::super::ClaudeHost;
use super::lines::{Forward, Line, read_at};
use super::place::Transcript;
use crate::model::{ClaudeMessageUsage, ClaudeTokens, UsagePlace};
use crate::usage::claude_cost::{Served, claude_cost};

/// Bytes before the offset that must still be there.
const GUARD: u64 = 64;
/// What is read before it is stored, so that a long transcript neither fills
/// the memory nor begins again when the app ends.
const SLICE: u64 = if cfg!(test) { 4 * 1024 } else { 8 << 20 };
/// Subagents have subagents, and workflows have folders of them.
const MAX_DEPTH: usize = 4;
const MAX_FILES: usize = 10_000;

#[derive(Deserialize)]
struct Entry {
    r#type: String,
    timestamp: Option<String>,
    message: Option<Message>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Prompted {
    r#type: String,
    prompt_id: Option<String>,
    prompt_source: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation: Option<CacheCreation>,
    server_tool_use: Option<ServerTools>,
    speed: Option<String>,
    inference_geo: Option<String>,
}

#[derive(Deserialize)]
struct CacheCreation {
    ephemeral_1h_input_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct ServerTools {
    web_search_requests: Option<u64>,
}

/// The messages of one slice of a transcript.
pub(in super::super) struct Slice {
    /// Each message once, as its last line has it.
    pub messages: Vec<ClaudeMessageUsage>,
    /// Go on from here.
    pub place: UsagePlace,
}

impl Transcript {
    /// Where the conversation `claude_id` of a session is, which need not be
    /// the one that the session has saved. May block.
    pub(in super::super) fn of_conversation(
        host: &dyn ClaudeHost,
        id: &str,
        claude_id: &str,
    ) -> Option<Self> {
        Some(Self::saved(host, id).ok()??.next_to(claude_id))
    }

    /// The transcripts of the subagents, with their lengths. May block.
    pub(in super::super) fn of_subagents(&self) -> Vec<(Self, u64)> {
        let mut found = Vec::new();
        let folder = self.beside(&self.path().with_extension("").join("subagents"));
        if folder.resolve().is_ok() {
            self.collect(folder.path(), MAX_DEPTH, &mut found);
        }
        found
    }

    fn collect(&self, folder: &Path, depth: usize, found: &mut Vec<(Self, u64)>) {
        let Ok(entries) = folder.read_dir() else {
            return;
        };
        for entry in entries.flatten() {
            // Neither follows a link.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth > 0 {
                self.collect(&path, depth - 1, found);
            }
            let is_transcript = path.extension().is_some_and(|end| end == "jsonl");
            if kind.is_file()
                && is_transcript
                && found.len() < MAX_FILES
                && let Ok(about) = entry.metadata()
            {
                found.push((self.beside(&path), about.len()));
            }
        }
    }

    /// What came after `place`. `Ok(None)` when nothing did. A half line at
    /// the end is left for the next time. May block.
    pub(in super::super) fn usage_after(&self, place: &UsagePlace) -> io::Result<Option<Slice>> {
        let Some(file) = self.open()? else {
            return Ok(None);
        };
        let guard = place.guard.len();
        let is_same = place.offset >= guard as u64
            && read_at(&file, place.offset - guard as u64, guard)
                .is_ok_and(|now| now == place.guard);
        // Another file with the same name is read from its beginning.
        let start = if is_same { place.offset } else { 0 };
        let mut lines = Forward::new(&file, start, file.metadata()?.len());
        let mut turn = place.turn.clone().filter(|_| is_same);
        let mut messages = HashMap::new();
        while lines.offset - start < SLICE
            && let Some(line) = lines.next()?
        {
            let Line::Text(_, bytes) = line else {
                continue;
            };
            if let Some(mut message) = parse(&bytes) {
                message.turn = turn.clone();
                messages.insert(message.message_id.clone(), message);
            } else if let Some(prompt) = prompt_of(&bytes) {
                turn = Some(prompt);
            }
        }
        let offset = lines.offset;
        if offset == start {
            return Ok(None);
        }
        let guard = offset.min(GUARD);
        Ok(Some(Slice {
            messages: messages.into_values().collect(),
            place: UsagePlace {
                offset,
                guard: read_at(&file, offset - guard, guard as usize)?,
                turn,
            },
        }))
    }
}

/// The prompt that a line of the user belongs to. One that waited in the
/// queue is read within the turn of another.
fn prompt_of(line: &[u8]) -> Option<String> {
    let line = std::str::from_utf8(line).ok()?;
    if !line.contains("\"promptId\"") {
        return None;
    }
    let entry: Prompted = serde_json::from_str(line).ok()?;
    let begins = entry.r#type == "user" && entry.prompt_source.as_deref() != Some("queued");
    entry.prompt_id.filter(|_| begins)
}

/// `None` for every line that isn't an answer of the API.
fn parse(line: &[u8]) -> Option<ClaudeMessageUsage> {
    let line = std::str::from_utf8(line).ok()?;
    // Most lines are something else, and some of them are long.
    if !line.contains("\"usage\"") || !line.contains("\"assistant\"") {
        return None;
    }
    let entry: Entry = serde_json::from_str(line).ok()?;
    let message = entry.message.filter(|_| entry.r#type == "assistant")?;
    let (message_id, model, usage) = (message.id?, message.model?, message.usage?);
    let at = DateTime::parse_from_rfc3339(&entry.timestamp?).ok()?;
    // No number of tokens is near this, and their sums must fit.
    let count = |tokens: Option<u64>| tokens.unwrap_or(0).min(1 << 40);
    let written = count(usage.cache_creation_input_tokens);
    let hour = usage
        .cache_creation
        .and_then(|c| c.ephemeral_1h_input_tokens);
    let hour = count(hour).min(written);
    let tokens = ClaudeTokens {
        input: count(usage.input_tokens),
        output: count(usage.output_tokens),
        cache_read: count(usage.cache_read_input_tokens),
        cache_write_5m: written - hour,
        cache_write_1h: hour,
    };
    // Claude's own notes look like messages, too.
    if tokens == ClaudeTokens::default() || model == "<synthetic>" {
        return None;
    }
    let searches = usage.server_tool_use.and_then(|t| t.web_search_requests);
    let served = Served {
        fast: usage.speed.as_deref() == Some("fast"),
        geo: usage.inference_geo.as_deref(),
        web_searches: count(searches),
    };
    Some(ClaudeMessageUsage {
        cost_usd: claude_cost(&model, &tokens, served),
        message_id,
        turn: None,
        model,
        tokens,
        created_at: utc(at.with_timezone(&Utc)),
    })
}

/// As SQLite's `datetime()` writes it.
pub(in super::super) fn utc(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S").to_string()
}
