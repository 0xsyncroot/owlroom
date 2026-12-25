//! Types one message into Claude's input box and sends it.
//!
//! One rule: the box was empty before, holds exactly this message afterwards,
//! and still does in the moment before Enter. A menu, a question or the text
//! of a person would take the Enter otherwise.

use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::attachments::Prompt;
use super::manager::{ClaudeSessions, Running, lock};
use super::message::Message;
use super::prompt::{
    NOT_CONFIRMED, NOT_TAKEN, POLL, SOMEONE_IS_TYPING, WAITING_FOR_ANSWER, ends_with_a_name,
};
use super::screen::{dense, dense_text};
use super::{Moment, NOT_FOUND, Viewer};

/// How long somebody gets to send or remove what they typed.
const DRAFT_WAIT: Duration = Duration::from_secs(4);
const ECHO_WAIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 2 });
/// The same while nothing tells that Claude has read the paste: on a busy
/// computer it may stand still for long.
const STILL_WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 30 });
/// Between the paste showing up and Enter, so they are not read as one.
const BEFORE_ENTER: Duration = Duration::from_millis(60);
/// A redraw comes in pieces, and the box is not whole in between.
const REDRAW_WAIT: Duration = Duration::from_millis(300);
/// How long Claude may take to let go of the message after Enter.
const SENT_WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 5 });
/// The same while Claude draws nothing at all.
const SENT_STILL_WAIT: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 30 });
/// How long the box may go on showing a message that Claude has already.
const EMPTY_WAIT: Duration = Duration::from_secs(30);
const ECHO_CHARS: usize = 16;
const ECHO_BYTES: usize = 256 * 1024;
/// Takes a paste out again: Ctrl+U, which erases one row, more often than a
/// paste has rows before Claude folds it up. In small bursts, since many
/// characters at once count as a paste themselves. Ctrl+C would stop Claude
/// and leave the text while it works. Open questions ignore Ctrl+U.
const ERASE: &[u8] = &[0x15; 10];
const ERASE_TIMES: usize = 6;
const BETWEEN_ERASES: Duration = Duration::from_millis(40);

/// Claude gets its time from when it moves. While it stands still, nothing is
/// known yet about what it makes of our keys.
struct Patience {
    since: Instant,
    moved: Option<Instant>,
}

impl Patience {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            moved: None,
        }
    }

    fn is_over(&mut self, stands_still: bool, moving: Duration, still: Duration) -> bool {
        if stands_still && self.moved.is_none() {
            return self.since.elapsed() >= still;
        }
        self.moved.get_or_insert_with(Instant::now).elapsed() >= moving
    }

    /// Whether Claude stood still for longer than `usual`, before it moved.
    fn was_long(&self, usual: Duration) -> bool {
        self.moved
            .is_none_or(|moved| moved.duration_since(self.since) >= usual)
    }
}

/// What the input box holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    Message,
    /// Not all of the message, and nothing else.
    Part,
    Nothing,
    Other,
    /// Claude shows something else in its place.
    NoBox,
    /// This run has not shown a box that we recognise.
    NeverABox,
}

impl Seen {
    fn why_not(self) -> String {
        let why = match self {
            Self::Message | Self::Part | Self::Nothing => NOT_TAKEN,
            Self::Other => SOMEONE_IS_TYPING,
            Self::NoBox | Self::NeverABox => WAITING_FOR_ANSWER,
        };
        why.to_string()
    }
}

impl ClaudeSessions {
    /// The keyboard, once nothing waits for Enter in the box: ours would send
    /// it too.
    pub(super) async fn empty_line<'a>(
        &self,
        id: &str,
        running: &'a Running,
    ) -> Result<tokio::sync::MutexGuard<'a, ()>, String> {
        let (asked_at, before) = (Instant::now(), self.drawn(id)?);
        let mut was_empty = true;
        loop {
            let input = running.input.lock().await;
            let input_box = self.hub.input_box(id);
            let is_empty = input_box.as_ref().is_none_or(|shown| shown.is_empty());
            let is_hidden = input_box.is_none() && self.hub.had_box(id);
            let has_draft = self.hub.has_draft(id);
            let drawn = self.drawn(id)?;
            let (is_settled, is_ours, is_entered) = {
                let mut left = lock(&running.left_behind);
                let is_settled = left.is_settled(drawn);
                if is_empty && !is_hidden && !has_draft && is_settled {
                    left.forget();
                    return Ok(input);
                }
                let shown = input_box.as_ref();
                let is_ours = shown.is_some_and(|shown| left.is_all_of(shown, has_draft));
                let is_entered = !has_draft && shown.is_some_and(|shown| left.is_entered(shown));
                (is_settled, is_ours, is_entered)
            };
            if is_ours && is_settled {
                // Claude drew it after we had given up.
                self.erase(id, running).await?;
            }
            was_empty &= input_box.is_some() && is_empty;
            // Nobody typed, and Claude has drawn nothing since: what shows is
            // most likely the message before ours, which it has taken.
            let is_old = !is_empty && !has_draft && drawn == before;
            let wait = match (is_entered, is_old) {
                (true, _) => EMPTY_WAIT,
                (_, true) => STILL_WAIT,
                _ => DRAFT_WAIT,
            };
            if asked_at.elapsed() >= wait.max(DRAFT_WAIT) {
                // The keys looked like a draft, but the box knows better.
                if was_empty && self.hub.forget_draft(id, DRAFT_WAIT) {
                    return Ok(input);
                }
                let why = match (is_hidden, is_ours || is_entered) {
                    (true, _) => Seen::NoBox,
                    (_, true) => Seen::Message,
                    _ => Seen::Other,
                };
                return Err(why.why_not());
            }
            drop(input);
            tokio::time::sleep(POLL).await;
        }
    }

    /// With the keyboard and an empty box.
    pub(super) async fn paste_and_enter(
        &self,
        id: &str,
        running: &Running,
        prompt: &Prompt,
        sender: &Viewer,
    ) -> Result<(), String> {
        self.nothing_open(id)?;
        let named = || Arc::new(Message::new(&prompt.all_named()));
        // Without a box nobody can see whether Claude took the pictures.
        let mut message = match self.hub.input_box(id) {
            Some(_) => Arc::new(Message::with_pictures(prompt)),
            None => named(),
        };
        let mut pasted = self.paste(id, running, &message, sender).await;
        if let Err(why) = &pasted {
            let is_out = self.take_out(id, running, &message).await?;
            if is_out && why == NOT_TAKEN {
                self.nothing_open(id)?;
                message = named();
                pasted = self.paste(id, running, &message, sender).await;
                if pasted.is_err() {
                    self.take_out(id, running, &message).await?;
                }
            }
        }
        pasted?;
        let taken = self.hub.taken(id);
        self.hub.sending(id, &message.text, sender, Moment::now());
        let sent = match running.pty.write(b"\r").await {
            Ok(()) => self.let_go(id, running, &message, taken).await,
            Err(e) => {
                lock(&running.left_behind).add(&message);
                Err(e)
            }
        };
        if sent.is_err() {
            self.hub.not_sent(id);
        }
        sent
    }

    fn look(&self, id: &str, message: &Message) -> Seen {
        match self.hub.input_box(id) {
            Some(shown) if shown.holds(message) => Seen::Message,
            Some(shown) if shown.is_empty() => Seen::Nothing,
            Some(shown) if shown.is_from(message) => Seen::Part,
            Some(_) => Seen::Other,
            None if self.hub.had_box(id) => Seen::NoBox,
            None => Seen::NeverABox,
        }
    }

    /// How much Claude has written so far.
    fn drawn(&self, id: &str) -> Result<u64, String> {
        let output = self.hub.output_since(id, u64::MAX, 0);
        Ok(output.ok_or("Claude has ended")?.0)
    }

    /// Returns when Enter may be pressed.
    async fn paste(
        &self,
        id: &str,
        running: &Running,
        message: &Message,
        sender: &Viewer,
    ) -> Result<(), String> {
        self.paste_pictures(id, running, message).await?;
        let before = self.drawn(id)?;
        if !message.text.is_empty() {
            running.pty.write(pasted(&message.text).as_bytes()).await?;
        }
        let mut patience = Patience::new();
        loop {
            let seen = self.look(id, message);
            let is_there = match seen {
                Seen::Message => true,
                Seen::NeverABox => {
                    let output = self.hub.output_since(id, before, ECHO_BYTES);
                    contains(&output.ok_or("Claude has ended")?.1, &message.text)
                }
                _ => false,
            };
            if is_there {
                break;
            }
            // An empty box, whatever else Claude draws, has not had it.
            let is_unread = self.drawn(id)? == before || seen == Seen::Nothing;
            if patience.is_over(is_unread, ECHO_WAIT, STILL_WAIT) {
                self.nothing_open(id)?;
                return Err(seen.why_not());
            }
            tokio::time::sleep(POLL).await;
        }
        if ends_with_a_name(&message.text) || message.text.ends_with('\\') {
            running.pty.write(b" ").await?;
        }
        tokio::time::sleep(BEFORE_ENTER).await;
        let deadline = Instant::now() + REDRAW_WAIT;
        loop {
            if !self.may_send(id, sender) {
                return Err(NOT_FOUND.to_string());
            }
            self.nothing_open(id)?;
            match self.look(id, message) {
                Seen::Message | Seen::NeverABox => return Ok(()),
                seen if Instant::now() >= deadline => return Err(seen.why_not()),
                _ => tokio::time::sleep(POLL).await,
            }
        }
    }

    /// Claude reads a picture when its path is pasted alone, and shows a
    /// number for it. One that it can't read stays a path.
    async fn paste_pictures(
        &self,
        id: &str,
        running: &Running,
        message: &Message,
    ) -> Result<(), String> {
        for (at, path) in message.pictures.iter().enumerate() {
            let before = self.drawn(id)?;
            running.pty.write(pasted(path).as_bytes()).await?;
            let mut patience = Patience::new();
            loop {
                let input_box = self.hub.input_box(id);
                if input_box.is_some_and(|shown| shown.holds_pictures(message, at + 1)) {
                    break;
                }
                let is_unread = self.drawn(id)? == before;
                if patience.is_over(is_unread, ECHO_WAIT, STILL_WAIT) {
                    self.nothing_open(id)?;
                    return Err(self.look(id, message).why_not());
                }
                tokio::time::sleep(POLL).await;
            }
        }
        Ok(())
    }

    /// Remove our own text, which would be sent with whatever comes next.
    /// True when Claude has done so.
    async fn take_out(
        &self,
        id: &str,
        running: &Running,
        message: &Arc<Message>,
    ) -> Result<bool, String> {
        lock(&running.left_behind).add(message);
        if matches!(self.look(id, message), Seen::Other | Seen::NoBox) {
            return Ok(false);
        }
        let before = self.erase(id, running).await?;
        let deadline = Instant::now() + REDRAW_WAIT;
        loop {
            // While it is stuck, Claude may still have to read the paste.
            let has_moved = self.drawn(id)? > before;
            if has_moved && self.look(id, message) == Seen::Nothing {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// How much Claude had written just before the last keys.
    async fn erase(&self, id: &str, running: &Running) -> Result<u64, String> {
        let mut before = 0;
        for _ in 0..ERASE_TIMES {
            before = self.drawn(id)?;
            lock(&running.left_behind).typed(before);
            running.pty.write(ERASE).await?;
            tokio::time::sleep(BETWEEN_ERASES).await;
        }
        Ok(before)
    }

    /// After Enter: the box is without the message, or Claude's hook said
    /// that it has it. Enter is never pressed again.
    async fn let_go(
        &self,
        id: &str,
        running: &Running,
        message: &Arc<Message>,
        taken: u64,
    ) -> Result<(), String> {
        // Ended with it, such as `/exit`.
        let Ok(before) = self.drawn(id) else {
            return Ok(());
        };
        let mut patience = Patience::new();
        let is_sent =
            |seen: Seen| !matches!(seen, Seen::Message | Seen::Part) || self.hub.taken(id) > taken;
        while !is_sent(self.look(id, message)) {
            let stands_still = self.drawn(id).is_ok_and(|now| now == before);
            if !patience.is_over(stands_still, SENT_WAIT, SENT_STILL_WAIT) {
                tokio::time::sleep(POLL).await;
                continue;
            }
            if patience.was_long(SENT_WAIT) {
                // It may read Enter later.
                let mut left = lock(&running.left_behind);
                left.add(message);
                left.typed(before);
                return Err(NOT_CONFIRMED.to_string());
            }
            self.take_out(id, running, message).await?;
            let is_late = self.hub.taken(id) > taken;
            return is_late.then_some(()).ok_or_else(|| NOT_TAKEN.to_string());
        }
        if matches!(self.look(id, message), Seen::Message | Seen::Part) {
            lock(&running.left_behind).entered(message);
        }
        Ok(())
    }
}

fn pasted(text: &str) -> String {
    format!("\x1b[200~{text}\x1b[201~")
}

/// Whether the message, or Claude's mark for a long one, is in `output`. A
/// small terminal shows only the end.
fn contains(output: &[u8], text: &str) -> bool {
    let shown = dense_text(output);
    let text: Vec<char> = dense(text).chars().collect();
    let start: String = text.iter().take(ECHO_CHARS).collect();
    let end: String = text[text.len().saturating_sub(ECHO_CHARS)..]
        .iter()
        .collect();
    shown.contains(&start) || shown.contains(&end) || shown.contains("[Pastedtext")
}
