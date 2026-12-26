//! Types one message into Claude's input box and sends it.
//!
//! One rule: the box was empty before, holds exactly this message afterwards,
//! and still does in the moment before Enter. A menu, a question or the text
//! of a person would take the Enter otherwise.

use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::attachments::Prompt;
use super::input_box::InputBox;
use super::left_behind::EMPTY_WAIT;
use super::manager::{ClaudeSessions, Running, lock};
use super::message::{Fit, Message};
use super::prompt::{
    ENDED, NOT_CONFIRMED, NOT_TAKEN, POLL, SOMEONE_IS_TYPING, WAITING_FOR_ANSWER, ends_with_a_name,
};
use super::screen::{dense, dense_text};
use super::{Moment, NOT_FOUND, Viewer};
use crate::claude_sign_in::SignIn;

/// How long somebody gets to send or remove what they typed.
const DRAFT_WAIT: Duration = Duration::from_secs(4);
const ECHO_WAIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 2 });
/// The same while nothing tells that Claude has read the paste: on a busy
/// computer it may stand still for long.
const STILL_WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 30 });
/// A long text gets more time: the console of Windows hands it on letter by
/// letter, and Claude folds it up only once it has all of it, and may show
/// nothing before.
const WAIT_PER_KB: Duration = Duration::from_secs(1);
const LONGEST_FOR_TEXT: Duration = Duration::from_secs(90);
/// Nothing more comes when the box stays as it is for so long.
const COMPLETE_AFTER: Duration = Duration::from_millis(400);
/// Between the paste showing up and Enter, so they are not read as one.
const BEFORE_ENTER: Duration = Duration::from_millis(60);
/// A redraw comes in pieces, and the box is not whole in between.
const REDRAW_WAIT: Duration = Duration::from_millis(300);
/// How long Claude may take to let go of the message after Enter.
const SENT_WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 5 });
/// The same while Claude draws nothing at all.
const SENT_STILL_WAIT: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 30 });
const ECHO_CHARS: usize = 16;
const ECHO_BYTES: usize = 256 * 1024;
/// Takes a paste out again: Ctrl+U, which erases one row, more often than a
/// paste has rows before Claude folds it up. In small bursts, since many
/// characters at once count as a paste themselves. Ctrl+C would stop Claude
/// and leave the text while it works. Open questions ignore Ctrl+U.
const ERASE: &[u8] = &[0x15; 10];
const ERASE_TIMES: usize = 6;
/// For a box with one page of text. Longer ones get more.
const EMPTY_TIMES: usize = 4;
/// Ctrl+S: Claude puts the text of the box aside, and back by itself after
/// the next message. In an empty box it puts it back at once.
const ASIDE: &[u8] = b"\x13";
/// Whoever is about to press Enter gets this long, and so does Claude to
/// empty the box.
const ASIDE_AFTER: Duration = Duration::from_millis(500);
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

    /// It has not come to our keys yet, whatever it drew.
    fn starts_over(&mut self) {
        self.moved = None;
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
    /// The message as far as one can tell, see [`Fit::Seems`].
    Pieces,
    /// Not all of the message, or what became of our keys, and nothing else.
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
            Self::Message | Self::Pieces | Self::Part | Self::Nothing => NOT_TAKEN,
            Self::Other => SOMEONE_IS_TYPING,
            Self::NoBox | Self::NeverABox => WAITING_FOR_ANSWER,
        };
        why.to_string()
    }
}

/// What became of the text in the box.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Aside {
    /// The box is empty now.
    Put,
    /// It is a text of Claude, and goes away when somebody types.
    Hint,
    No,
}

/// The keyboard, with an empty box.
pub(super) struct EmptyLine<'a> {
    _input: tokio::sync::MutexGuard<'a, ()>,
    /// Somebody's text was in the box, and Claude keeps it.
    has_put_aside: bool,
}

impl ClaudeSessions {
    /// How to ask whether somebody is signed in for this session. `None` while
    /// Claude covers its input box: its own sign-in waits for Enter at its end,
    /// and would take a message for that. A run that began without the saved
    /// key goes on without it, so that one does not count there.
    pub fn signs_in_with(&self, id: &str, mut sign_in: SignIn) -> Option<SignIn> {
        if self.hides_box(id) {
            return None;
        }
        if self.hub.runs_without_key(id) {
            sign_in.key = Ok(None);
        }
        Some(sign_in)
    }

    /// Whether Claude runs and shows something in the place of its input box,
    /// such as its sign-in or what it says at the end of that.
    pub(super) fn hides_box(&self, id: &str) -> bool {
        let shown = match self.running(id) {
            Some(running) => self.box_or_ours(id, &running),
            None => self.hub.input_box(id),
        };
        shown.is_none() && self.hub.has_box(id)
    }

    /// The input box. One that is higher than the screen looks like other
    /// things that Claude shows, so it counts only with our own text in it.
    fn box_or_ours(&self, id: &str, running: &Running) -> Option<InputBox> {
        self.hub.input_box(id).or_else(|| {
            let high = self.hub.high_box(id)?;
            let has_draft = self.hub.has_draft(id);
            let is_ours = lock(&running.left_behind).is_all_of(&high, has_draft);
            is_ours.then_some(high)
        })
    }

    /// The keyboard, once nothing waits for Enter in the box: ours would send
    /// it too.
    pub(super) async fn empty_line<'a>(
        &self,
        id: &str,
        running: &'a Running,
    ) -> Result<EmptyLine<'a>, String> {
        self.leave_side_question(id, running).await?;
        let (asked_at, before) = (Instant::now(), self.drawn(id)?);
        let mut was_empty = true;
        let mut may_put_aside = true;
        let line = |input, has_put_aside| EmptyLine {
            _input: input,
            has_put_aside,
        };
        loop {
            let input = running.input.lock().await;
            let has_draft = self.hub.has_draft(id);
            let input_box = self.box_or_ours(id, running);
            let is_empty = input_box.as_ref().is_none_or(|shown| shown.is_empty());
            let is_hidden = input_box.is_none() && self.hub.has_box(id);
            let drawn = self.drawn(id)?;
            let (is_settled, is_ours, is_entered) = {
                let mut left = lock(&running.left_behind);
                let is_settled = left.is_settled(drawn);
                if is_empty && !is_hidden && !has_draft && is_settled {
                    left.forget();
                    return Ok(line(input, false));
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
            let is_theirs = !is_empty && !is_ours && !is_entered;
            if is_theirs && may_put_aside && asked_at.elapsed() >= ASIDE_AFTER {
                may_put_aside = false;
                let aside = self.put_aside(id, running).await?;
                if aside == Aside::Put
                    || aside == Aside::Hint && self.hub.forget_draft(id, DRAFT_WAIT)
                {
                    lock(&running.left_behind).forget();
                    return Ok(line(input, aside == Aside::Put));
                }
                // Claude keeps one text aside, and has one already.
                if let Some(shown) = self.hub.input_box(id)
                    && lock(&running.left_behind).has_come_back(&shown)
                {
                    drop(input);
                    continue;
                }
            }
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
                    return Ok(line(input, false));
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

    /// Claude keeps a text that somebody typed, and gives it back later. That
    /// also tells such a text from Claude's own, which stays where it is.
    async fn put_aside(&self, id: &str, running: &Running) -> Result<Aside, String> {
        if self.nothing_open(id).is_err() || !self.hub.can_go_aside(id) {
            return Ok(Aside::No);
        }
        let (before, shown) = (self.drawn(id)?, self.hub.input_box(id));
        let may_be_hint = shown.as_ref().is_some_and(InputBox::may_be_hint);
        let still = if may_be_hint { ECHO_WAIT } else { STILL_WAIT };
        running.pty.write(ASIDE).await?;
        let mut patience = Patience::new();
        loop {
            if self.hub.input_box(id).is_some_and(|shown| shown.is_empty()) {
                return Ok(Aside::Put);
            }
            if patience.is_over(self.drawn(id)? == before, ECHO_WAIT, still) {
                let is_hint = may_be_hint && self.hub.input_box(id) == shown;
                return Ok(if is_hint { Aside::Hint } else { Aside::No });
            }
            tokio::time::sleep(POLL).await;
        }
    }

    pub(super) async fn paste_and_enter(
        &self,
        id: &str,
        running: &Running,
        line: EmptyLine<'_>,
        prompt: &Prompt,
        sender: &Viewer,
    ) -> Result<(), String> {
        let sent = self.paste_once_or_twice(id, running, prompt, sender).await;
        let is_empty = || self.hub.input_box(id).is_some_and(|shown| shown.is_empty());
        if sent.is_err() && line.has_put_aside && is_empty() {
            // No message went out that would bring it back.
            running.pty.write(ASIDE).await?;
        }
        sent
    }

    /// The same for one of several, while the keyboard stays ours.
    pub(super) async fn paste_once_or_twice(
        &self,
        id: &str,
        running: &Running,
        prompt: &Prompt,
        sender: &Viewer,
    ) -> Result<(), String> {
        self.nothing_open(id)?;
        let named = || Arc::new(Message::new(&prompt.all_named()));
        // Without a box nobody can see whether Claude took the pictures.
        // One that is gone for a moment is only drawn again.
        let mut message = match self.hub.has_box(id) {
            true => Arc::new(Message::with_pictures(prompt)),
            false => named(),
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

    fn look(&self, id: &str, running: &Running, message: &Message) -> Seen {
        let is_ours = |shown: &InputBox| {
            let typed = self.hub.has_draft(id);
            shown.is_from(message) || lock(&running.left_behind).is_all_of(shown, typed)
        };
        match self.hub.input_box(id) {
            Some(shown) if shown.is_empty() => Seen::Nothing,
            Some(shown) => match shown.fit(message) {
                Fit::All => Seen::Message,
                Fit::Seems => Seen::Pieces,
                Fit::Begun => Seen::Part,
                Fit::No if is_ours(&shown) => Seen::Part,
                Fit::No => Seen::Other,
            },
            None if self.hub.has_box(id) => {
                let high = self.hub.high_box(id);
                match high.map_or(Fit::No, |shown| shown.fit(message)) {
                    Fit::All | Fit::Seems => Seen::Pieces,
                    Fit::Begun => Seen::Part,
                    Fit::No => Seen::NoBox,
                }
            }
            None => Seen::NeverABox,
        }
    }

    fn shown(&self, id: &str) -> Option<InputBox> {
        let input_box = self.hub.input_box(id);
        input_box.or_else(|| self.hub.high_box(id))
    }

    /// How much Claude has written so far.
    fn drawn(&self, id: &str) -> Result<u64, String> {
        let output = self.hub.output_since(id, u64::MAX, 0);
        Ok(output.ok_or(ENDED)?.0)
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
        let longer = time_to_read(message);
        let (mut shown, mut changed) = (None, Instant::now());
        loop {
            let seen = self.look(id, running, message);
            let is_ours = matches!(seen, Seen::Pieces | Seen::Part);
            let now = self.shown(id);
            if now != shown {
                (shown, changed) = (now, Instant::now());
                if is_ours {
                    patience.starts_over();
                }
            }
            let is_there = match seen {
                Seen::Message => true,
                Seen::Pieces => changed.elapsed() >= COMPLETE_AFTER,
                Seen::NeverABox => {
                    let output = self.hub.output_since(id, before, ECHO_BYTES);
                    contains(&output.ok_or(ENDED)?.1, &message.text)
                }
                _ => false,
            };
            if is_there {
                break;
            }
            // A box without it, whatever else Claude draws, has not had it.
            let is_empty = seen == Seen::Nothing
                || !message.pictures.is_empty()
                    && self.shows_only(id, message, message.pictures.len());
            if is_empty {
                patience.starts_over();
            }
            let is_unread = is_empty || self.drawn(id)? == before;
            let moving = match is_ours {
                true => ECHO_WAIT + longer,
                false => ECHO_WAIT,
            };
            if patience.is_over(is_unread, moving, STILL_WAIT + longer) {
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
            match self.look(id, running, message) {
                Seen::Message | Seen::Pieces | Seen::NeverABox => return Ok(()),
                seen if Instant::now() >= deadline => return Err(seen.why_not()),
                _ => tokio::time::sleep(POLL).await,
            }
        }
    }

    fn shows_only(&self, id: &str, message: &Message, pictures: usize) -> bool {
        let input_box = self.hub.input_box(id);
        input_box.is_some_and(|shown| shown.holds_pictures(message, pictures))
    }

    /// Claude reads a picture when its path is pasted alone, and shows a
    /// number for it. One that it can't read stays a path, which it shows
    /// soon. Until then it is reading, for seconds on a busy computer: what
    /// we typed meanwhile would stand next to the picture in the end.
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
            while !self.shows_only(id, message, at + 1) {
                let is_reading = self.drawn(id)? == before || self.shows_only(id, message, at);
                if is_reading {
                    patience.starts_over();
                }
                if patience.is_over(is_reading, ECHO_WAIT, STILL_WAIT) {
                    self.nothing_open(id)?;
                    return Err(self.look(id, running, message).why_not());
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
        if matches!(self.look(id, running, message), Seen::Other | Seen::NoBox) {
            return Ok(false);
        }
        let before = self.erase(id, running).await?;
        let deadline = Instant::now() + REDRAW_WAIT;
        loop {
            // While it is stuck, Claude may still have to read the paste.
            let has_moved = self.drawn(id)? > before;
            if has_moved && self.look(id, running, message) == Seen::Nothing {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// Empty the box, whatever is in its `rows`. True when Claude has done so.
    pub(super) async fn empty_box(
        &self,
        id: &str,
        running: &Running,
        rows: usize,
    ) -> Result<bool, String> {
        for _ in 0..EMPTY_TIMES + rows / (ERASE.len() * ERASE_TIMES) {
            self.erase(id, running).await?;
            let deadline = Instant::now() + REDRAW_WAIT;
            while Instant::now() < deadline {
                if self.hub.input_box(id).is_some_and(|shown| shown.is_empty()) {
                    return Ok(true);
                }
                tokio::time::sleep(POLL).await;
            }
        }
        Ok(false)
    }

    /// The text of somebody that was in the box goes back there.
    pub(super) async fn put_back(&self, running: &Running, line: EmptyLine<'_>) {
        if line.has_put_aside {
            let _ = running.pty.write(ASIDE).await;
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
        let is_sent = |seen: Seen| !is_still_there(seen) || self.hub.taken(id) > taken;
        let longer = time_to_read(message);
        let mut shown = self.shown(id);
        while !is_sent(self.look(id, running, message)) {
            let stands_still = self.drawn(id).is_ok_and(|now| now == before);
            let now = self.shown(id);
            if now != shown {
                // The rest of the text still comes in, and Enter behind it.
                shown = now;
                patience.starts_over();
            }
            if !patience.is_over(stands_still, SENT_WAIT + longer, SENT_STILL_WAIT + longer) {
                tokio::time::sleep(POLL).await;
                continue;
            }
            if patience.was_long(SENT_WAIT + longer) {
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
        let is_shown = is_still_there(self.look(id, running, message));
        lock(&running.left_behind).entered(message, is_shown);
        Ok(())
    }
}

fn time_to_read(message: &Message) -> Duration {
    let for_text = WAIT_PER_KB * (message.text.len() / 1024) as u32;
    for_text.min(LONGEST_FOR_TEXT)
}

fn is_still_there(seen: Seen) -> bool {
    matches!(seen, Seen::Message | Seen::Pieces | Seen::Part)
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
