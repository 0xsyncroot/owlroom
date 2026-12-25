//! Sends a prompt into a session the way a person would: paste, look, Enter.
//!
//! Enter is the dangerous part. While Claude asks for permission or shows a
//! question, Enter answers it. So it is sent only when Claude has said it is
//! not asking anything and the pasted text stands in the input box alone.

use std::time::Duration;

use tokio::time::Instant;

use super::attachments::Prompt;
use super::hub::Hub;
use super::manager::ClaudeSessions;
use super::message::Message;
use super::screen::dense_text;
use super::{Moment, NOT_FOUND, Viewer};

/// Why a prompt was not sent.
pub const WAITING_FOR_ANSWER: &str = "Claude is waiting for an answer in its terminal";
pub const SOMEONE_IS_TYPING: &str = "Someone is typing in this session.";
pub const NOT_TAKEN: &str = "Claude did not take the message. Try again.";
/// Enter was pressed, and nothing tells whether Claude has read it.
pub const NOT_CONFIRMED: &str =
    "Claude did not confirm the message. Look at the session before you send it again.";
pub const MANY_MESSAGES: &str = "Other messages go in first. Try again in a moment.";
pub const STILL_STARTING: &str = "Claude is still starting. Try again in a moment.";

/// More is work for a file, and would keep others waiting.
const MAX_PROMPT_BYTES: usize = 1_000_000;

/// How long Claude may take to accept input after it started.
const READY_WAIT: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 30 });
/// How long a prompt waits behind others.
const TURN_WAIT: Duration = Duration::from_secs(if cfg!(test) { 15 } else { 60 });
pub(super) const POLL: Duration = Duration::from_millis(25);
/// How far back to look for an open list of choices, in bytes.
const SCREEN_BYTES: usize = 4 * 1024;
impl ClaudeSessions {
    /// Send `text` as a prompt, starting Claude if needed. Fails without
    /// pressing Enter when Claude waits for an answer.
    pub async fn send_prompt(
        self: &std::sync::Arc<Self>,
        id: &str,
        text: &str,
        sender: Viewer,
    ) -> Result<(), String> {
        self.send_with_files(id, text.into(), sender).await
    }

    /// The same for a prompt with files.
    pub async fn send_with_files(
        self: &std::sync::Arc<Self>,
        id: &str,
        mut prompt: Prompt,
        sender: Viewer,
    ) -> Result<(), String> {
        if prompt.text.len() > MAX_PROMPT_BYTES {
            return Err("This message is too long. Put it into a file".to_string());
        }
        let sender = self.colored(sender);
        if !sender.is_session() {
            prompt.text = self.tags_for_claude(prompt.text);
        }
        let may_send = || self.may_send(id, &sender);
        if !may_send() {
            return Err(NOT_FOUND.to_string());
        }
        if Message::with_pictures(&prompt).is_blank() {
            return Err("There is nothing to send".to_string());
        }
        let announced = self.chats.announce(id, &prompt, &sender);
        let mut to_paste = Some(prompt);
        if self.running(id).is_none() {
            let turn = self.start_turn(id).await;
            if self.running(id).is_none() {
                // Pictures have to be pasted.
                let with = to_paste.take_if(|prompt| prompt.pictures.is_empty());
                let with = with.as_ref().map(|prompt| (&*prompt.text, &sender));
                let (_, text) = self.start(turn, id, with, None).await?;
                to_paste = to_paste.or(text.as_deref().map(Prompt::from));
            }
        }
        if let Some(prompt) = to_paste {
            let running = self.running(id).ok_or("Claude ended while starting")?;
            self.wait_until_ready(id).await?;
            let turn = tokio::time::timeout(TURN_WAIT, running.turn.lock()).await;
            let _turn = turn.map_err(|_| MANY_MESSAGES)?;
            let line = self.empty_line(id, &running).await?;
            if !may_send() {
                return Err(NOT_FOUND.to_string());
            }
            self.paste_and_enter(id, &running, line, &prompt, &sender)
                .await?;
        }
        announced.taken();
        self.hub.sent(id, sender, Moment::now());
        self.touched(id);
        Ok(())
    }

    /// Asked again after every wait: sharing, a pairing or the connection may
    /// have ended.
    pub(super) fn may_send(&self, id: &str, sender: &Viewer) -> bool {
        let is_ours = sender.is_local() || sender.is_session();
        !sender.is_gone() && (is_ours || self.is_shared(id))
    }

    /// Without the input lock: a person may have to answer a question first,
    /// such as whether to trust the folder.
    async fn wait_until_ready(&self, id: &str) -> Result<(), String> {
        let deadline = Instant::now() + READY_WAIT;
        loop {
            // Notes when it is there.
            self.hub.input_box(id);
            let asks = self.question(id).is_some();
            if !asks {
                self.nothing_open(id)?;
                let has_tool = || self.chats.tool_of(id).is_none_or(|tool| tool.is_ready());
                if self.hub.takes_prompt(id, Moment::now()) && has_tool() {
                    return Ok(());
                }
            }
            if Instant::now() >= deadline {
                let why = if asks {
                    WAITING_FOR_ANSWER
                } else {
                    STILL_STARTING
                };
                return Err(why.to_string());
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// Fails while Claude shows something that takes the next key as an
    /// answer.
    pub(super) fn nothing_open(&self, id: &str) -> Result<(), String> {
        let (hooked, waiting) = self.hub.waiting(id).ok_or("Claude has ended")?;
        let open = match waiting {
            Some(reason) => reason.needs_answer(),
            // Hooks are off or not there yet: look at the screen. Above the
            // input box may stand a message that begins like a choice.
            None if !hooked && self.hub.input_box(id).is_none() => {
                let has_choices = self.question(id).is_some()
                    || shown_text(&self.hub, id, SCREEN_BYTES)
                        .is_some_and(|text| shows_choices(&text));
                // It may have been drawn just now.
                has_choices && self.hub.input_box(id).is_none()
            }
            None => false,
        };
        if open {
            return Err(WAITING_FOR_ANSWER.to_string());
        }
        Ok(())
    }
}

/// The last `bytes` of the output, without escapes and whitespace.
pub(super) fn shown_text(hub: &Hub, id: &str, bytes: usize) -> Option<String> {
    let (_, screen) = hub.output_since(id, 0, bytes)?;
    Some(dense_text(&screen))
}

/// Whether Claude shows its suggestions for the last word, a file or another
/// session. Enter picks one then instead of sending. Claude takes the space
/// that closes them off the prompt again.
pub(super) fn ends_with_a_name(text: &str) -> bool {
    let line = text.rsplit('\n').next().unwrap_or_default();
    let word = line.rsplit(char::is_whitespace).next().unwrap_or_default();
    let quoted = line.rsplit_once("@\"").map(|(_, name)| name);
    // At or before the closing quote.
    let in_quotes = |name: &str| name.find('"').is_none_or(|end| end + 1 == name.len());
    word.contains('@') || quoted.is_some_and(in_quotes)
}

/// Claude's menus mark the current choice like `❯ 1. Yes`.
fn shows_choices(dense: &str) -> bool {
    dense.split('❯').skip(1).any(|after| {
        let rest = after.trim_start_matches(|c: char| c.is_ascii_digit());
        rest.len() < after.len() && rest.starts_with('.')
    })
}

#[cfg(test)]
mod tests {
    use super::super::screen::dense;
    use super::*;

    #[test]
    fn an_open_menu_is_recognised() {
        assert!(shows_choices(&dense(
            "Do you want to proceed?\n ❯ 1. Yes\n   2. No"
        )));
        assert!(shows_choices("❯2.No"));
        assert!(!shows_choices(&dense("❯ write 1. a list")));
        assert!(!shows_choices("1.one2.two"));
    }
}
