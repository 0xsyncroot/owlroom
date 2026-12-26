//! A person takes a message back that Claude has not read yet, to leave it
//! out or to change it. Claude has one key for this: Up in the empty box gives
//! back all that people wrote. So the others are sent again, in their order.
//! What other sessions wrote stays in Claude's queue all the time.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::time::Instant;

use super::attachments::Prompt;
use super::chat::{Sent, has_pictures};
use super::history::{clean_prompt, without_paste_marks};
use super::manager::{ClaudeSessions, Running, lock};
use super::prompt::{MANY_MESSAGES, POLL, TURN_WAIT};
use super::{Moment, NOT_FOUND, Viewer};

const UP: &[u8] = b"\x1b[A";
/// Claude writes down what it gives back in a tenth of a second.
const GIVEN_WITHIN: Duration = Duration::from_secs(3);

/// Claude has read it, or is about to.
pub const ALREADY_READ: &str = "Claude has this message already.";
pub const NOT_YOURS: &str = "Only the person who sent this message can take it back.";
const HAS_PICTURES: &str = "Another waiting message has a picture that would get lost. \
                            Take this one back in the terminal: press the Up key there.";
const BOX_NOT_EMPTY: &str = "The messages are in Claude's input box in the terminal now. \
                             Edit them there and press Enter.";

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct TakenBack {
    /// What it said, to be changed and sent again.
    pub text: String,
    /// Others that did not get back into the queue. Rare: Claude ended, or it
    /// asks something just now.
    pub not_sent: Vec<String>,
}

impl ClaudeSessions {
    /// Take back the last waiting message that says `text`, for `by`.
    pub async fn take_back(
        self: &Arc<Self>,
        id: &str,
        text: &str,
        by: &Viewer,
    ) -> Result<TakenBack, String> {
        if !self.may_send(id, by) {
            return Err(NOT_FOUND.to_string());
        }
        if let Some(prompt) = self.take_out_of_line(id, text, by)? {
            let (text, not_sent) = (prompt.text, Vec::new());
            return Ok(TakenBack { text, not_sent });
        }
        self.may_take_back(id, text, by)?;
        let running = self.running(id).ok_or(NOT_FOUND)?;
        self.nothing_open(id)?;
        // The others go back in where nobody else sends.
        let line = self.chats.line(id);
        let place = tokio::time::timeout(TURN_WAIT, line.lock()).await;
        let _place = place.map_err(|_| MANY_MESSAGES)?;
        let turn = tokio::time::timeout(TURN_WAIT, running.turn.lock()).await;
        let _turn = turn.map_err(|_| MANY_MESSAGES)?;
        let line = self.empty_line(id, &running).await?;
        self.nothing_open(id)?;
        // Claude may have read some while others were typing.
        self.may_take_back(id, text, by)?;

        let given = self.all_given_back(id, &running).await?;
        if given.is_empty() {
            // The key showed an older message instead.
            self.empty_box(id, &running, 0).await?;
            self.put_back(&running, line).await;
            return Err(ALREADY_READ.to_string());
        }
        // At least: a narrow window makes more rows of them.
        let rows = |raw: &String| raw.lines().map(|line| 1 + line.len() / 40).sum::<usize>();
        let rows = given.iter().map(rows).sum();
        if !self.empty_box(id, &running, rows).await? {
            return Err(BOX_NOT_EMPTY.to_string());
        }
        let is_it = |raw: &String| clean_prompt(raw) == text;
        let at = given.iter().rposition(is_it);
        let mut taken = TakenBack::default();
        for (n, raw) in given.iter().enumerate() {
            if Some(n) == at {
                taken.text = self.as_written(id, raw).prompt.text;
            } else if self.send_again(id, &running, raw).await.is_err() {
                taken.not_sent.push(self.as_written(id, raw).prompt.text);
            }
        }
        if given.len() == usize::from(at.is_some()) {
            self.put_back(&running, line).await;
        }
        self.touched(id);
        if at.is_none() && taken.not_sent.is_empty() {
            return Err(ALREADY_READ.to_string());
        }
        self.did(
            id,
            "message_taken_back",
            &clean_prompt(&taken.text),
            Some(by),
        );
        Ok(taken)
    }

    fn may_take_back(&self, id: &str, text: &str, by: &Viewer) -> Result<(), String> {
        let queue = self.chats.queue(id);
        let at = queue.iter().rposition(|one| one.text == text);
        let at = at.ok_or(ALREADY_READ)?;
        if !by.is_local() && queue[at].by.as_ref() != Some(&by.id) {
            return Err(NOT_YOURS.to_string());
        }
        let is_lost = |text: &str| {
            let sent = self.chats.sent_as(id, text);
            has_pictures(text) && sent.is_none_or(|sent| sent.prompt.pictures.is_empty())
        };
        let mut others = queue.iter().enumerate().filter(|(n, _)| *n != at);
        match others.any(|(_, one)| is_lost(&one.text)) {
            true => Err(HAS_PICTURES.to_string()),
            false => Ok(()),
        }
    }

    /// Press the key, and read what Claude gives back for it.
    async fn all_given_back(&self, id: &str, running: &Running) -> Result<Vec<String>, String> {
        let (host, sessions) = (self.host().ok_or(NOT_FOUND)?, self.weak());
        let of = id.to_string();
        let begin = move || {
            let sessions = sessions.upgrade().ok_or(NOT_FOUND)?;
            sessions.chats.given_back(&*host, &of)
        };
        let mut log = tokio::task::spawn_blocking(begin)
            .await
            .map_err(|e| e.to_string())??;
        running.pty.write(UP).await?;
        let deadline = Instant::now() + GIVEN_WITHIN;
        let mut given = Vec::new();
        loop {
            // Claude writes the lines one after the other.
            tokio::time::sleep(POLL * 2).await;
            let look = move || (log.look(), log);
            let (new, back) = tokio::task::spawn_blocking(look)
                .await
                .map_err(|e| e.to_string())?;
            log = back;
            let is_all = new.is_empty() && !given.is_empty();
            given.extend(new);
            if is_all || Instant::now() >= deadline {
                return Ok(given);
            }
        }
    }

    fn as_written(&self, id: &str, raw: &str) -> Sent {
        self.chats.sent_as(id, raw).unwrap_or_else(|| {
            let prompt = Prompt::from(without_paste_marks(raw).trim());
            Sent::new(raw, prompt, Viewer::new(super::LOCAL_VIEWER, "", ""))
        })
    }

    async fn send_again(&self, id: &str, running: &Running, raw: &str) -> Result<(), String> {
        let Sent { prompt, sender, .. } = self.as_written(id, raw);
        let announced = self.chats.announce(id, &prompt, &sender);
        announced.goes();
        lock(&running.again).push(clean_prompt(raw));
        self.paste_once_or_twice(id, running, &prompt, &sender)
            .await?;
        announced.taken();
        self.hub.sent(id, sender, Moment::now());
        Ok(())
    }

    /// Whether Claude's note about `text` is about one that went back into its
    /// queue. The history and those who were tagged know it already.
    pub(super) fn is_told_again(&self, id: &str, pty_id: u64, text: &str) -> bool {
        let running = self.running(id).filter(|one| one.pty_id == pty_id);
        running.is_some_and(|running| {
            let mut again = lock(&running.again);
            let at = again.iter().position(|one| one == text);
            at.map(|at| again.remove(at)).is_some()
        })
    }
}
