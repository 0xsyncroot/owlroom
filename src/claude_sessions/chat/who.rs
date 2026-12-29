//! Who sent the prompts of a transcript. Claude is told only in a shared
//! session, and in words for it (see `by_whom`), so the names come from the
//! history that is kept next to it.

use super::super::ClaudeHost;
use super::super::team::Team;
use super::{Body, ChatEntry, Sender, files};
use crate::model::ClaudePromptSender;

/// A prompt may wait this long until Claude takes it.
const MAX_WAIT_MS: i64 = 10 * 60 * 1000;
/// One that was sent while Claude worked waits until that is done.
const MAX_QUEUED_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_PROMPTS: u32 = 2000;

/// Fill in the senders. Returns the ids of the prompts that the history does
/// not know. May block.
pub(super) fn fill_in(
    host: &dyn ClaudeHost,
    team: &Team,
    id: &str,
    entries: &mut [ChatEntry],
) -> Result<Vec<String>, String> {
    let is_prompt = |entry: &&mut ChatEntry| matches!(entry.body, Body::Prompt { .. });
    let mut prompts: Vec<_> = entries.iter_mut().filter(is_prompt).collect();
    let times = || prompts.iter().map(|entry| entry.at_ms);
    let (Some(first), Some(last)) = (times().min(), times().max()) else {
        return Ok(Vec::new());
    };
    let was_queued = prompts.iter().any(|entry| entry.prompt_id.is_none());
    let wait = if was_queued {
        MAX_QUEUED_MS
    } else {
        MAX_WAIT_MS
    };
    let around = (first - wait, last + MAX_WAIT_MS);
    // Until it is found, and also when that fails.
    for entry in &mut prompts {
        if let Body::Prompt { unknown_sender, .. } = &mut entry.body {
            *unknown_sender = true;
        }
    }
    let db = host.open_db()?;
    let mut known = db
        .claude_prompt_senders(id, around, MAX_PROMPTS)
        .map_err(|e| e.to_string())?;
    let made_ms = db.chat_session_made_ms(id).map_err(|e| e.to_string())?;
    // The version before didn't store on which machine a prompt was sent.
    let is_old = |one: &&mut ClaudePromptSender| one.prompt_id.is_none() && !one.from_host;
    let mut old = known.iter_mut().filter(is_old).peekable();
    if old.peek().is_some() {
        let ours = host.own_names();
        old.for_each(|one| one.from_host = ours.contains(&one.name));
    }
    let mut unknown = Vec::new();
    for entry in &mut prompts {
        let found = sender_of(entry, &known);
        // The session goes on with a conversation from a terminal of this
        // machine.
        let is_from_before = made_ms.is_some_and(|made_ms| entry.at_ms < made_ms);
        if found.is_none() && !is_from_before {
            unknown.push(entry.id.clone());
        }
        let Body::Prompt {
            sender,
            unknown_sender,
            ..
        } = &mut entry.body
        else {
            continue;
        };
        if let Some(found) = found {
            *unknown_sender = !found.from_host && found.name.is_empty();
            let shown = !found.from_host && !found.name.is_empty();
            *sender = shown.then(|| Sender {
                name: found.name.clone(),
                color: team.color_of(&found.name, false),
                role: Some(found.role.clone()).filter(|role| !role.is_empty()),
            });
        } else if is_from_before {
            *unknown_sender = false;
        }
    }
    Ok(unknown)
}

/// The history has `@Mai` where Claude got `+Mai`.
pub(super) fn is_same(kept: &str, text: &str) -> bool {
    use super::super::team_tags::{FOR_CLAUDE, FOR_PEOPLE};
    let (kept, text) = (kept.trim(), text.trim());
    // Both marks take one byte.
    kept.len() == text.len()
        && kept
            .chars()
            .zip(text.chars())
            .all(|(kept, given)| kept == given || (kept, given) == (FOR_PEOPLE, FOR_CLAUDE))
}

/// Two people who send the same words at the same time may be mixed up when
/// Claude gave neither prompt an id: nothing else tells them apart.
fn sender_of<'a>(
    entry: &ChatEntry,
    known: &'a [ClaudePromptSender],
) -> Option<&'a ClaudePromptSender> {
    let Body::Prompt { text, files, .. } = &entry.body else {
        return None;
    };
    let text = &files::as_kept(text, files);
    let id = entry.prompt_id.as_deref();
    let away = |one: &&ClaudePromptSender| (one.sent_at_ms - entry.at_ms).abs();
    let same_text = |one: &&ClaudePromptSender| is_same(&one.text, text);
    let same_id = |one: &&ClaudePromptSender| id.is_some() && one.prompt_id.as_deref() == id;
    // One that was sent in the middle of a turn has the id of that turn, and
    // no id at all in the transcript.
    let one_of_two = |one: &&ClaudePromptSender| {
        let since = entry.at_ms - one.sent_at_ms;
        let was_queued = id.is_none() && one.prompt_id.is_some();
        ((id.is_none() || one.prompt_id.is_none()) && away(one) <= MAX_WAIT_MS)
            || (was_queued && (0..=MAX_QUEUED_MS).contains(&since))
    };
    let of_id = || {
        let mut all = known.iter().filter(same_id);
        all.next().filter(|_| all.next().is_none())
    };
    known
        .iter()
        .filter(|one| same_id(one) && same_text(one))
        .min_by_key(away)
        .or_else(of_id)
        .or_else(|| {
            let close = known.iter().filter(|one| one_of_two(one) && same_text(one));
            close.min_by_key(away)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(prompt_id: Option<&str>, at: i64, name: &str, text: &str) -> ClaudePromptSender {
        ClaudePromptSender {
            prompt_id: prompt_id.map(str::to_string),
            sent_at_ms: at,
            name: name.into(),
            text: text.into(),
            ..ClaudePromptSender::default()
        }
    }

    #[test]
    fn a_prompt_is_found_by_its_id_and_words() {
        let known = [
            known(Some("p1"), 1000, "Mai", "do it"),
            // Sent while Claude worked on the first one.
            known(Some("p1"), 2000, "An", "and this"),
            known(None, 3000, "Old", "again"),
            known(None, 90_000, "Older", "again"),
            known(Some("p2"), 4000, "Ha", "with a [Pasted text]"),
            known(Some("p3"), 5000, "Tu", "when you are done"),
        ];
        let find = |id: Option<&str>, at_ms, text: &str| {
            let entry = ChatEntry {
                id: "e".into(),
                at_ms,
                prompt_id: id.map(str::to_string),
                body: Body::Prompt {
                    text: text.into(),
                    images: 0,
                    files: Vec::new(),
                    sender: None,
                    unknown_sender: false,
                },
            };
            sender_of(&entry, &known).map(|one| one.name.clone())
        };
        let name = |name: &str| Some(name.to_string());
        assert_eq!(find(Some("p1"), 1100, "do it"), name("Mai"));
        assert_eq!(find(None, 9000, "and this"), name("An"));
        assert_eq!(find(Some("p9"), 3100, "again"), name("Old"));
        assert_eq!(find(Some("p2"), 4100, "with a long text"), name("Ha"));
        // Claude worked on for hours before it took this one.
        let hours = 3 * 3_600_000;
        assert_eq!(find(None, hours, "when you are done"), name("Tu"));
        assert_eq!(find(None, -hours, "when you are done"), None, "sent later");
        assert_eq!(find(Some("p1"), 1100, "never sent"), None);
        assert_eq!(find(Some("p9"), 1100, "do it"), None, "another prompt");
        assert_eq!(find(None, 5_000_000, "again"), None, "long ago");
    }
}
