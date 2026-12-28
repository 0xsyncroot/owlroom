//! Who sent which prompt to a session, kept for the people who share it.
//!
//! The words come from Claude's own `UserPromptSubmit` hook. They are stored
//! on the machine that runs the session and never written to a log. The first
//! one also gives a new session its name.

use std::collections::{HashMap, VecDeque};

use super::attachments::{as_typed, in_place_of_words};
use super::is_invisible_format;
#[cfg(any(feature = "native-pty", test))]
use super::printable;

/// Longest prompt kept, in characters.
pub const MAX_PROMPT_CHARS: usize = 10_000;
const MAX_PASTE_ID: usize = 16;
#[cfg(any(feature = "native-pty", test))]
const MAX_NAME_CHARS: usize = 48;
#[cfg(any(feature = "native-pty", test))]
const MAX_PREVIEW_CHARS: usize = 160;

/// `raw` as people read it: with its line breaks, without control and
/// invisible characters and without the marks Claude puts around a long
/// paste. Files that were sent along are left out, unless there is nothing
/// else. At most [`MAX_PROMPT_CHARS`], the last one `…` if there was more.
pub fn clean_prompt(raw: &str) -> String {
    let typed = as_typed(raw);
    if typed.text.trim().is_empty() && (typed.has_pictures || !typed.files.is_empty()) {
        return clean_text(&in_place_of_words(typed.has_pictures, &typed.files));
    }
    clean_text(typed.text)
}

/// The same with all that is in it.
pub(super) fn clean_text(raw: &str) -> String {
    let text = raw.replace("\r\n", "\n").replace(['\r', '\u{2028}'], "\n");
    let text = without_paste_marks(&text);
    let mut kept = text
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !(c.is_control() || is_invisible_format(*c)));
    let mut text: String = kept.by_ref().take(MAX_PROMPT_CHARS).collect();
    if kept.next().is_some() {
        text.pop();
        text.push('…');
    }
    text
}

/// Claude Code hands a longer paste on as
/// `\n\n<pasted_content id="1f">\n…\n</pasted_content id="1f">\n`, without the
/// line breaks at either end of the prompt.
///
/// Reads the text twice, however many marks it has: Claude waits meanwhile.
pub(super) fn without_paste_marks(text: &str) -> String {
    const OPEN: &str = "<pasted_content id=\"";
    const OPEN_END: &str = "\">\n";
    const CLOSE: &str = "\n</pasted_content id=\"";
    const CLOSE_END: &str = "\">";
    // The id after a mark, which is short, and where the mark ends.
    let id_at = |start: usize, end: &str| {
        let after = &text.as_bytes()[start..];
        let after = &after[..after.len().min(MAX_PASTE_ID + end.len())];
        let length = after.windows(end.len()).position(|w| w == end.as_bytes())?;
        Some((text.get(start..start + length)?, start + length + end.len()))
    };
    let mut ends: HashMap<&str, VecDeque<(usize, usize)>> = HashMap::new();
    for (at, _) in text.match_indices(CLOSE) {
        if let Some((id, end)) = id_at(at + CLOSE.len(), CLOSE_END) {
            ends.entry(id).or_default().push_back((at, end));
        }
    }
    let mut clean = String::with_capacity(text.len());
    let mut done = 0;
    for (at, _) in text.match_indices(OPEN) {
        if at < done {
            continue;
        }
        let before = &text[done..at];
        let first = before.is_empty() && clean.is_empty();
        let found = id_at(at + OPEN.len(), OPEN_END).and_then(|(id, body)| {
            let ends = ends.get_mut(id)?;
            while ends.front().is_some_and(|(at, _)| *at < body) {
                ends.pop_front();
            }
            let (body_end, end) = *ends.front()?;
            let line_ends = text[end..].starts_with('\n');
            (line_ends || end == text.len())
                .then(|| (&text[body..body_end], end + usize::from(line_ends)))
        });
        let before = before.strip_suffix("\n\n").or(first.then_some(""));
        if let (Some(before), Some((pasted, end))) = (before, found) {
            clean.push_str(before);
            clean.push_str(pasted);
            done = end;
        }
    }
    clean.push_str(&text[done..]);
    clean
}

/// Begins the notice that another session is done, see `chat/idle.rs`.
pub(super) const IDLE_NOTICE: &str = "[Cross-session idle notice]";

/// Claude tells itself about finished background work, about its messages to
/// other sessions and when those are done in the same way, and hands on what
/// they write.
pub(super) fn is_from_a_person(prompt: &str) -> bool {
    let nothing = prompt.trim().is_empty();
    let own = [
        "<task-notification>",
        "[Cross-session delivery notice]",
        IDLE_NOTICE,
    ];
    let own = own.iter().any(|by| prompt.trim_start().starts_with(by));
    let of_claude = peer_message(prompt).is_some()
        || agent_message(prompt).is_some()
        || teammate_messages(prompt).is_some();
    !nothing && !own && !of_claude
}

const FROM_SESSION: &str = "Another Claude session sent a message:";

/// The name and the words of another Claude session, when `prompt` is a
/// message from one:
/// `<cross-session-message from="…" from-name="Lead" from-mode="…">`.
pub(super) fn peer_message(prompt: &str) -> Option<(String, &str)> {
    message_in(prompt, "cross-session-message", "from-name")
}

/// The same for a helper that this session has started (`Agent`):
/// `<agent-message from="…">`, with its name, or its id when it has none.
pub(super) fn agent_message(prompt: &str) -> Option<(String, &str)> {
    message_in(prompt, "agent-message", "from")
}

fn message_in<'a>(prompt: &'a str, tag: &str, named: &str) -> Option<(String, &'a str)> {
    let text = prompt.trim();
    let text = text
        .strip_prefix(FROM_SESSION)
        .map_or(text, str::trim_start);
    let after = text.strip_prefix('<')?.strip_prefix(tag)?;
    if !after.starts_with([' ', '>', '\n']) {
        return None;
    }
    let (attributes, body) = after.split_once('>').unwrap_or((after, ""));
    let name = attributes.split_once(&format!(" {named}=\""));
    let name = name.and_then(|(_, rest)| rest.split_once('"'));
    let end = body.rfind(&format!("</{tag}>"));
    let body = body[..end.unwrap_or(body.len())].trim_matches(['\r', '\n']);
    Some((
        name.map_or(String::new(), |(name, _)| name.to_string()),
        body,
    ))
}

/// What helpers with a name (`@s1-tables`) wrote, when `prompt` is from them:
/// the name and the text of each. Claude Code hands on several at once:
/// `<teammate-message teammate_id="…" color="…">`.
pub(super) fn teammate_messages(prompt: &str) -> Option<Vec<(&str, &str)>> {
    const TAG: &str = "<teammate-message ";
    const END: &str = "</teammate-message>";
    let text = prompt.trim_start();
    let mut rest = text
        .strip_prefix(FROM_SESSION)
        .map_or(text, str::trim_start);
    let mut all = Vec::new();
    while let Some(after) = rest.strip_prefix(TAG) {
        let (attributes, body) = after.split_once('>').unwrap_or((after, ""));
        let (body, after) = body.split_once(END).unwrap_or((body, ""));
        let name = attributes.split_once("teammate_id=\"");
        let name = name.and_then(|(_, name)| name.split_once('"'));
        all.push((name.map_or("", |(name, _)| name), body.trim()));
        rest = after.trim_start();
    }
    (!all.is_empty()).then_some(all)
}

/// A name for a session that begins with `prompt`. `None` for a command, which
/// says nothing about the work.
#[cfg(any(feature = "native-pty", test))]
pub(super) fn name_from(prompt: &str) -> Option<String> {
    let line = prompt.lines().map(printable);
    let line = line.map(|line| line.trim().to_string());
    let line = line.into_iter().find(|line| !line.is_empty())?;
    let says_nothing = line.starts_with(['/', '!']) || line == super::attachments::HEADING;
    (!says_nothing).then(|| shorten(&line, MAX_NAME_CHARS))
}

/// `title` as the name of a session.
#[cfg(feature = "native-pty")]
pub(super) fn short_name(title: &str) -> Option<String> {
    let line = printable(title);
    let line = line.trim();
    (!line.is_empty()).then(|| shorten(line, MAX_NAME_CHARS))
}

/// `prompt` on one line.
#[cfg(any(feature = "native-pty", test))]
pub(super) fn preview(prompt: &str) -> String {
    one_line(prompt, MAX_PREVIEW_CHARS)
}

/// The same with at most `max` characters.
#[cfg(any(feature = "native-pty", test))]
pub(super) fn one_line(prompt: &str, max: usize) -> String {
    let visible = printable(prompt);
    let words: Vec<&str> = visible.split_whitespace().collect();
    shorten(&words.join(" "), max)
}

/// At most `max` characters, cut between two words where there are any.
#[cfg(any(feature = "native-pty", test))]
fn shorten(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_string();
    }
    let start: String = line.chars().take(max).collect();
    let end = start.rfind(' ').filter(|end| *end > 0);
    let whole = match end {
        Some(end) => start[..end].to_string(),
        None => start.chars().take(max - 1).collect(),
    };
    format!("{}…", whole.trim_end())
}

#[cfg(feature = "native-pty")]
mod store {
    use std::sync::{Arc, Weak};

    use tokio::sync::mpsc;

    use super::super::activity;
    use super::super::hub::Prompt;
    use super::super::manager::ClaudeSessions;
    use super::super::{ClaudeHost, LastPrompt, Viewer};
    use crate::model::{
        ClaudePromptSender, ClaudeSessionEvent, ClaudeSessionEventRow, ClaudeSessionPrompt,
    };

    const DEFAULT_PAGE: u64 = 100;
    const LONGEST_PAGE: u64 = 500;

    /// Stores the prompts of one process, in the order of the hooks and
    /// without keeping Claude waiting. Ends when the sender is dropped.
    pub(in super::super) fn recorder(
        sessions: Weak<ClaudeSessions>,
        id: String,
        pty_id: u64,
    ) -> mpsc::UnboundedSender<Prompt> {
        let (sender, mut prompts) = mpsc::unbounded_channel::<Prompt>();
        tokio::spawn(async move {
            while let Some(prompt) = prompts.recv().await {
                let Some(sessions) = sessions.upgrade() else {
                    return;
                };
                let is_work = super::name_from(&prompt.text).is_some();
                match sessions.store(&id, prompt).await {
                    Ok(prompt) => {
                        if sessions.hub.recorded(&id, pty_id, prompt, is_work) {
                            sessions.touched(&id);
                        }
                    }
                    Err(e) => {
                        tracing::warn!(target: "owlroom::pty", chat_session_id = %id, "could not save who sent a prompt: {e}");
                    }
                }
            }
        });
        sender
    }

    fn last(sessions: &ClaudeSessions, prompt: ClaudeSessionPrompt) -> LastPrompt {
        LastPrompt {
            id: prompt.id,
            at_ms: prompt.sent_at_ms,
            preview: super::preview(&prompt.text),
            color: sessions.team.color_of(&prompt.name, prompt.from_host),
            name: prompt.name,
            role: prompt.role,
        }
    }

    /// The newest prompt of an earlier run. May block.
    pub(in super::super) fn last_prompt(
        sessions: &ClaudeSessions,
        host: &dyn ClaudeHost,
        id: &str,
    ) -> Option<LastPrompt> {
        let newest = host
            .open_db()
            .ok()?
            .list_claude_session_prompts(id, None, 1);
        newest.ok()?.pop().map(|prompt| last(sessions, prompt))
    }

    /// What the session began with, except commands. May block.
    pub(in super::super) fn first_prompt(
        sessions: &ClaudeSessions,
        host: &dyn ClaudeHost,
        id: &str,
    ) -> Option<LastPrompt> {
        let first = host.open_db().ok()?.first_claude_session_prompts(id, 20);
        let mut first = first.ok()?.into_iter();
        let first = first.find(|prompt| super::name_from(&prompt.text).is_some());
        first.map(|prompt| last(sessions, prompt))
    }

    /// May block.
    fn save(
        sessions: &ClaudeSessions,
        host: &dyn ClaudeHost,
        id: &str,
        prompt: Prompt,
    ) -> Result<LastPrompt, String> {
        let db = host.open_db()?;
        let from_host = prompt.sender.as_ref().is_some_and(Viewer::is_local);
        let pairing = prompt.sender.as_ref().map_or("", Viewer::pairing);
        let pairing = pairing.to_string();
        let (name, role) = prompt
            .sender
            .map_or_else(Default::default, |v| (v.name, v.role));
        let sent = ClaudePromptSender {
            prompt_id: prompt.prompt_id,
            sent_at_ms: i64::try_from(prompt.sent_at_ms).unwrap_or(i64::MAX),
            name,
            role,
            from_host,
            pairing,
            text: prompt.text,
        };
        // Whole at once: the chat may look for it at any time.
        let row = db.add_claude_session_prompt(id, &sent);
        let row = row.map_err(|e| e.to_string())?;
        if let Some(new_name) = super::name_from(&sent.text)
            && let Ok(true) = db.name_new_chat_session(id, &new_name)
        {
            host.renamed(id, &new_name);
        }
        let entry = ClaudeSessionEventRow {
            id: format!("m{row}"),
            chat_session_id: id.to_string(),
            event: ClaudeSessionEvent {
                at_ms: sent.sent_at_ms,
                kind: "message".to_string(),
                who_name: Some(sent.name.clone()).filter(|name| !name.is_empty()),
                who_role: Some(sent.role.clone()).filter(|role| !role.is_empty()),
                from_host,
                pairing: sent.pairing.clone(),
                text: sent.text.clone(),
                detail: None,
                prompt_id: sent.prompt_id,
            },
        };
        activity::tell(host, &sessions.team, &db, entry);
        let saved = ClaudeSessionPrompt {
            id: row,
            sent_at_ms: sent.sent_at_ms,
            name: sent.name,
            role: sent.role,
            from_host,
            color: None,
            text: sent.text,
        };
        Ok(last(sessions, saved))
    }

    impl ClaudeSessions {
        async fn store(&self, id: &str, prompt: Prompt) -> Result<LastPrompt, String> {
            let (id, host) = (id.to_string(), self.host().ok_or("not ready")?);
            let sessions = self.weak().upgrade().ok_or("not ready")?;
            let write = move || save(&sessions, &*host, &id, prompt);
            tokio::task::spawn_blocking(write)
                .await
                // What it says may have words of the prompt in it.
                .map_err(|_| "The history could not be saved".to_string())?
        }

        /// The prompts of a session, running or not: the newest page before
        /// `before_id`, oldest first.
        pub async fn list_prompts(
            self: &Arc<Self>,
            id: &str,
            before_id: Option<i64>,
            limit: Option<u64>,
        ) -> Result<Vec<ClaudeSessionPrompt>, String> {
            let (id, host) = (id.to_string(), self.host().ok_or("not ready")?);
            let limit = limit.unwrap_or(DEFAULT_PAGE).clamp(1, LONGEST_PAGE) as u32;
            let sessions = self.clone();
            let read = move || {
                let prompts = host
                    .open_db()?
                    .list_claude_session_prompts(&id, before_id, limit);
                let mut prompts = prompts.map_err(|e| e.to_string())?;
                for prompt in &mut prompts {
                    prompt.color = sessions.team.color_of(&prompt.name, prompt.from_host);
                }
                Ok(prompts)
            };
            tokio::task::spawn_blocking(read)
                .await
                // What it says may have words of the prompt in it.
                .map_err(|_| "The history could not be read".to_string())?
        }
    }
}

#[cfg(feature = "native-pty")]
pub(super) use store::{first_prompt, last_prompt, recorder};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_keeps_its_lines_and_loses_what_can_not_be_seen() {
        let raw = "Xin chào\r\n\tcác bạn\u{202e}\u{7}\n\nhết \u{1b}[31m";
        assert_eq!(clean_prompt(raw), "Xin chào\n\tcác bạn\n\nhết [31m");
        let family = "👨\u{200d}👩";
        assert_eq!(clean_prompt(family), family);
        let long = clean_prompt(&"ệ".repeat(MAX_PROMPT_CHARS + 1));
        assert_eq!(long.chars().count(), MAX_PROMPT_CHARS);
        assert!(long.ends_with("ệ…"));
        let fits = "ệ".repeat(MAX_PROMPT_CHARS);
        assert_eq!(clean_prompt(&fits), fits);
        assert_eq!(clean_prompt(&long), long);
    }

    #[test]
    fn a_session_is_named_after_its_first_words() {
        let name = |prompt: &str| name_from(prompt);
        assert_eq!(
            name("\n  Sửa lỗi\tđăng nhập \nchi tiết").as_deref(),
            Some("Sửa lỗi đăng nhập")
        );
        let long = "Rà soát toàn bộ luồng đăng nhập và sửa lỗi hết phiên trên máy phụ";
        let short = name(long).unwrap();
        assert_eq!(short, "Rà soát toàn bộ luồng đăng nhập và sửa lỗi hết…");
        let fits = "x".repeat(48);
        assert_eq!(name(&fits), Some(fits.clone()));
        assert_eq!(name(&"x".repeat(49)), Some(format!("{}…", &fits[..47])));
        for nothing in [
            "/review now",
            " !ls",
            "",
            " \n",
            "Attached files:\n- /a.png",
        ] {
            assert_eq!(name(nothing), None, "{nothing:?}");
        }
    }

    #[test]
    fn a_preview_is_one_short_line() {
        assert_eq!(preview("một\n\n  hai\u{202e}\tba "), "một hai ba");
        let long = preview(&"từ ".repeat(200));
        assert!(long.chars().count() <= 160 && long.ends_with("từ…"));
    }

    /// Every session waits for the one that is cleaned.
    #[test]
    fn a_text_full_of_marks_is_cleaned_quickly() {
        let started = super::super::work_done();
        let mark = "\n\n<pasted_content id=\"1\">\n";
        clean_prompt(&mark.repeat((8 << 20) / mark.len()));
        let mut ids = String::new();
        for n in 0..200_000 {
            ids += &format!("\n\n<pasted_content id=\"{n}\">\nx");
        }
        clean_prompt(&ids);
        let work = super::super::work_done() - started;
        assert!(work.as_secs() < 2, "{work:?}");
    }

    /// As Claude Code 2.1.354 sends them.
    #[test]
    fn marks_around_a_paste_go_away() {
        let one = "\n\n<pasted_content id=\"50d0\">\nmột\nhai\n</pasted_content id=\"50d0\">\n";
        assert_eq!(clean_prompt(one), "một\nhai");
        let two = format!("a: {one} b {}", one.replace("50d0", "2"));
        assert_eq!(clean_prompt(&two), "a: một\nhai b một\nhai");
        // Without the empty lines when the whole prompt is a paste.
        assert_eq!(clean_prompt(one.trim()), "một\nhai");
        assert_eq!(clean_prompt(&format!("a {}", one.trim_end())), "a một\nhai");
        for typed in [
            "x\n\n<pasted_content id=\"5\">\nno end",
            "why <pasted_content id=\"5\">\nx\n</pasted_content id=\"5\">\n?",
        ] {
            assert_eq!(clean_prompt(typed), typed);
        }
    }

    #[test]
    fn claude_does_not_count_as_a_person() {
        let note = "<task-notification>\n<task-id>b1</task-id>";
        assert!(!is_from_a_person(note));
        assert!(!is_from_a_person(" \n"));
        assert!(is_from_a_person("what is a <task-notification>?"));
        let of_delivery = "[Cross-session delivery notice] Your message to another session was";
        assert!(!is_from_a_person(of_delivery));
        let of_idle = "[Cross-session idle notice] \"web\", which you asked to be notified about,";
        assert!(!is_from_a_person(of_idle));
        assert!(is_from_a_person("what is a [Cross-session idle notice]?"));
    }

    /// As 2.1.358 sends it on Windows.
    #[test]
    fn another_session_does_not_count_as_a_person() {
        let raw = "<cross-session-message from=\"uds:\\\\.\\pipe\\LOCAL\\cc-msg-1\" \
                   from-name=\"silver-woad-68\" from-mode=\"prompting\">\nLàm đi\n2 > 1\n\
                   </cross-session-message>";
        let intro = format!("Another Claude session sent a message:\n{raw}");
        for raw in [raw, intro.as_str()] {
            assert!(!is_from_a_person(raw));
            let (name, words) = peer_message(raw).unwrap();
            assert_eq!((name.as_str(), words), ("silver-woad-68", "Làm đi\n2 > 1"));
        }
        let asks = "what is a <cross-session-message from-name=\"x\">?";
        assert!(is_from_a_person(asks) && peer_message(asks).is_none());
        assert!(!is_from_a_person("<cross-session-message from=\"cut"));
    }
}
