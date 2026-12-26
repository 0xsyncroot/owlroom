//! Messages of people never bounce because Claude can't take one right now.
//! Each session has one line for them. The first one is tried again until it
//! is in, and those behind it keep their order. Everybody sees what waits and
//! why, and whoever sent it may take it out.
//!
//! A message comes back only when it can't go in any more: Claude has ended,
//! or its sender may not write there now.

use std::any::Any;
use std::cell::Cell;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::Poll;
use std::time::Duration;

use tokio::time::Instant;

use super::attachments::Prompt;
use super::chat::{Announced, Go, Held};
use super::manager::ClaudeSessions;
use super::message::Message;
use super::prompt::{
    ENDED, MANY_MESSAGES, NOT_CONFIRMED, NOT_TAKEN, POLL, SOMEONE_IS_TYPING, STILL_STARTING,
    TURN_WAIT, WAITING_FOR_ANSWER,
};
use super::take_back::NOT_YOURS;
use super::{Moment, NOT_FOUND, Viewer};

/// More is work for a file, and would keep others waiting.
const MAX_PROMPT_BYTES: usize = 1_000_000;
/// Between two tries.
const AGAIN_AFTER: Duration = Duration::from_millis(300);
/// A message that is in by then never looked like it waits.
const SLOW: Duration = Duration::from_millis(1500);
/// Claude tells soon what it has got. So long until a message goes again that
/// it may have got.
const TOLD_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });

tokio::task_local! {
    static UNTIL_IN_LINE: Cell<Option<Box<dyn Any + Send>>>;
}

/// Run `call`, and drop `kept` as soon as it has put a message into the line,
/// or ends. What comes after it may go on then.
pub async fn until_in_line<T>(kept: impl Any + Send, call: impl Future<Output = T>) -> T {
    UNTIL_IN_LINE
        .scope(Cell::new(Some(Box::new(kept))), call)
        .await
}

/// A message whose sender may write to the session.
struct Letter {
    prompt: Prompt,
    sender: Viewer,
    announced: Announced,
    /// How many messages Claude had taken before.
    taken: u64,
    /// Enter was pressed, and Claude may still read it.
    is_unsure: bool,
    /// How long it took to type it, until Claude had it. Zero when Claude
    /// was started with it.
    typed_ms: AtomicU64,
}

/// Why it has to wait. `None`: waiting doesn't help.
fn held_for(why: &str) -> Option<Held> {
    match why {
        WAITING_FOR_ANSWER => Some(Held::Question),
        SOMEONE_IS_TYPING => Some(Held::Typing),
        STILL_STARTING => Some(Held::Starting),
        NOT_TAKEN | NOT_CONFIRMED | MANY_MESSAGES => Some(Held::Busy),
        _ => None,
    }
}

/// Whether Claude has a message that must not go there now.
fn is_over(go: Go) -> Option<bool> {
    match go {
        Go::Now => None,
        Go::IsIn => Some(true),
        Go::IsOut => Some(false),
    }
}

/// What the menus of the app type for a person. An older one on a paired
/// machine has them for every session.
fn only_claude_knows(text: &str) -> bool {
    let mut words = text.split_whitespace();
    match words.next() {
        Some("/rewind" | "/context" | "/plugin") => true,
        // Without a word behind them they open a menu that the others have, too.
        Some("/model" | "/effort" | "/cd" | "/add-dir") => words.next().is_some(),
        _ => false,
    }
}

impl ClaudeSessions {
    /// Send `text` as a prompt, starting Claude if needed. Tries once: fails
    /// without pressing Enter when Claude waits for an answer.
    pub async fn send_prompt(
        self: &Arc<Self>,
        id: &str,
        text: &str,
        sender: Viewer,
    ) -> Result<(), String> {
        self.send_with_files(id, text.into(), sender).await
    }

    /// The same for a prompt with files.
    pub async fn send_with_files(
        self: &Arc<Self>,
        id: &str,
        prompt: Prompt,
        sender: Viewer,
    ) -> Result<(), String> {
        let letter = self.letter(id, prompt, sender)?;
        let line = self.chats.line(id);
        let place = tokio::time::timeout(TURN_WAIT, line.lock()).await;
        let _place = place.map_err(|_| MANY_MESSAGES)?;
        let is_in = self.try_to_send(id, &letter, true).await?;
        self.arrived(id, letter, is_in);
        Ok(())
    }

    /// Send a message of a person, and wait for as long as it takes. Also
    /// fine when it was taken out of the line meanwhile.
    pub async fn deliver(
        self: &Arc<Self>,
        id: &str,
        prompt: Prompt,
        sender: Viewer,
    ) -> Result<(), String> {
        if !self.chats.has_room(id) {
            return Err(MANY_MESSAGES.to_string());
        }
        let came = Instant::now();
        // It goes to the Claude that runs now, or starts one.
        let runs = self.running(id).is_some();
        let mut letter = self.letter(id, prompt, sender)?;
        let slow = Instant::now() + SLOW;
        let line = self.chats.line(id);
        let mut place = pin!(tokio::task::unconstrained(line.lock()));
        // Asking once is what puts it into the line.
        let first = poll_fn(|cx| Poll::Ready(place.as_mut().poll(cx))).await;
        let _ = UNTIL_IN_LINE.try_with(Cell::take);
        let _place = match first {
            Poll::Ready(place) => place,
            Poll::Pending => tokio::select! {
                place = &mut place => place,
                () = tokio::time::sleep_until(slow) => {
                    letter.held(Held::Turn);
                    place.await
                }
            },
        };
        letter.taken = self.hub.taken(id);
        let mut is_first = true;
        let (mut tries, mut held_last) = (0u32, None);
        loop {
            tries += 1;
            let sent = {
                let trying = self.try_to_send(id, &letter, is_first && !runs);
                tokio::pin!(trying);
                tokio::select! {
                    sent = &mut trying => sent,
                    () = tokio::time::sleep_until(slow), if is_first => {
                        letter.announced.waits();
                        trying.await
                    }
                }
            };
            let why = match sent {
                Ok(is_in) => {
                    if is_in {
                        let all_ms = came.elapsed().as_millis() as u64;
                        let typed_ms = letter.typed_ms.load(Ordering::Relaxed);
                        tracing::info!(
                            target: "owlroom::latency",
                            chat_session_id = id,
                            from_here = letter.sender.is_local(),
                            waited_ms = all_ms.saturating_sub(typed_ms),
                            typed_ms,
                            tries,
                            held = ?held_last,
                            "message to Claude"
                        );
                    }
                    self.arrived(id, letter, is_in);
                    return Ok(());
                }
                Err(why) => why,
            };
            let held = held_for(&why).ok_or_else(|| why.clone())?;
            is_first = false;
            letter.is_unsure |= why == NOT_CONFIRMED;
            letter.held(held);
            held_last = Some(held);
            tokio::time::sleep(AGAIN_AFTER).await;
        }
    }

    /// Whether Claude has got it after all. The box is empty, so Claude has
    /// read all keys, and tells soon what they were.
    async fn has_got(&self, id: &str, letter: &Letter) -> bool {
        let until = Instant::now() + TOLD_WITHIN;
        loop {
            if letter.announced.is_in() || self.hub.taken(id) > letter.taken {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            tokio::time::sleep(POLL).await;
        }
    }

    fn letter(&self, id: &str, mut prompt: Prompt, sender: Viewer) -> Result<Letter, String> {
        if prompt.text.len() > MAX_PROMPT_BYTES {
            return Err("This message is too long. Put it into a file".to_string());
        }
        let sender = self.colored(sender);
        if !sender.is_session() {
            prompt.text = self.tags_for_claude(prompt.text);
        }
        if !self.may_send(id, &sender) {
            return Err(NOT_FOUND.to_string());
        }
        if Message::with_pictures(&prompt).is_blank() {
            return Err("There is nothing to send".to_string());
        }
        if only_claude_knows(&prompt.text) {
            let holder = self.holder(id)?;
            if !holder.is_claude() {
                let name = holder.name();
                return Err(format!("{name} does not know this command of Claude Code"));
            }
        }
        let announced = self.chats.announce(id, &prompt, &sender);
        Ok(Letter {
            prompt,
            sender,
            announced,
            taken: self.hub.taken(id),
            is_unsure: false,
            typed_ms: AtomicU64::new(0),
        })
    }

    fn arrived(&self, id: &str, letter: Letter, is_in: bool) {
        if is_in {
            letter.announced.taken();
            self.hub.sent(id, letter.sender, Moment::now());
            self.touched(id);
        }
    }

    /// Whether it went in: somebody may have taken it out of the line.
    /// `may_start`: else a Claude that has ended stays so.
    async fn try_to_send(
        self: &Arc<Self>,
        id: &str,
        letter: &Letter,
        may_start: bool,
    ) -> Result<bool, String> {
        let (sender, announced) = (&letter.sender, &letter.announced);
        let may_send = || match self.may_send(id, sender) {
            true => Ok(()),
            false => Err(NOT_FOUND.to_string()),
        };
        may_send()?;
        let mut to_paste = Some(letter.prompt.clone());
        self.needs(id).await;
        if self.running(id).is_none() {
            let rests = || self.hub.get(id).is_some_and(|live| live.resting);
            if !may_start && !rests() {
                return Err(ENDED.to_string());
            }
            let turn = self.start_turn(id).await;
            if self.running(id).is_none() {
                if let Some(is_in) = is_over(announced.goes()) {
                    return Ok(is_in);
                }
                // Pictures have to be pasted.
                let with = to_paste.take_if(|prompt| prompt.pictures.is_empty());
                let with = with.as_ref().map(|prompt| (&*prompt.text, sender));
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
            if letter.is_unsure && self.has_got(id, letter).await {
                self.put_back(&running, line).await;
                return Ok(true);
            }
            if let Err(why) = may_send() {
                self.put_back(&running, line).await;
                return Err(why);
            }
            if let Some(is_in) = is_over(announced.goes()) {
                self.put_back(&running, line).await;
                return Ok(is_in);
            }
            let typing = Instant::now();
            self.paste_and_enter(id, &running, line, &prompt, sender)
                .await?;
            let typed_ms = typing.elapsed().as_millis() as u64;
            letter.typed_ms.store(typed_ms, Ordering::Relaxed);
        }
        Ok(true)
    }

    /// Take a message out of the line that has not gone to Claude yet.
    /// `text` as the chat shows it.
    pub(super) fn take_out_of_line(
        &self,
        id: &str,
        text: &str,
        by: &Viewer,
    ) -> Result<Option<Prompt>, String> {
        let may = |sender: &str| by.is_local() || sender == by.id;
        let out = self.chats.take_out_of_line(id, text, may);
        let prompt = out.map_err(|()| NOT_YOURS)?;
        if let Some(prompt) = &prompt {
            self.did(id, "message_taken_back", &prompt.text, Some(by));
        }
        Ok(prompt)
    }
}

impl Letter {
    fn held(&mut self, held: Held) {
        // A command is no part of the conversation, but one that waits has to
        // be seen, too.
        if !self.sender.is_session() {
            self.announced.shown(&self.prompt, &self.sender);
        }
        self.announced.held(held);
    }
}
