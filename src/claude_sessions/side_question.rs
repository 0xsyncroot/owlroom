//! Claude Code's side question, `/btw`. Its panel stands in place of the
//! input box until somebody closes it, and everything for Claude waits behind
//! it: messages of people, of other sessions, and notes of background tasks.
//!
//! The chat shows what is in the panel. When something waits, or nobody looks
//! at the terminal, the app closes it like a person would, and the chat keeps
//! the answer: Claude Code writes it down nowhere, but shows the last one
//! again on a bare `/btw`.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::is_invisible_format;
use super::manager::{ClaudeSessions, Running};
use super::prompt::{POLL, WAITING_FOR_ANSWER};
use super::question::{QUESTION_CHANGED, goes_on, indent};

/// Closes the panel. So do Enter and Esc, but this key does nothing bad when
/// a person was faster: Enter would answer a question that came up, and Esc
/// would stop Claude.
const CLOSE: &[u8] = b" ";
/// How long Claude may take to close it.
const GONE_WAIT: Duration = Duration::from_secs(2);
/// A complete answer that nobody has touched for so long is closed.
const ALONE: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 5000 });
/// The same while somebody has the terminal open and may read there.
const WATCHED: Duration = Duration::from_millis(if cfg!(test) { 900 } else { 60_000 });
/// A screen that was drawn a moment ago may be half of one.
const DRAWN: Duration = Duration::from_millis(100);
/// How the line above the panel begins. It may hold a hint further on.
const TOP: &str = "▔▔▔▔▔";

/// A side question and what Claude has answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SideQuestion {
    pub id: String,
    /// One line, cut like in the terminal.
    pub question: String,
    /// As far as the terminal shows it. Empty while Claude thinks.
    pub answer: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub answering: bool,
    /// The terminal has more of the answer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// It is still open in the terminal.
    pub open: bool,
}

/// The panel on this screen, `rows` from the top.
fn read(rows: &[String]) -> Option<SideQuestion> {
    let top = rows.iter().rposition(|row| row.starts_with(TOP))?;
    let width = rows[top].chars().count();
    let shown = |row: &String| -> String {
        let seen = row.chars();
        let seen: String = seen
            .filter(|c| !c.is_control() && !is_invisible_format(*c))
            .collect();
        seen.trim_end().to_string()
    };
    let rows: Vec<String> = rows[top + 1..].iter().map(shown).collect();

    // Earlier ones stand above the last one.
    let asked = rows.iter().take_while(|row| !row.is_empty()).count();
    let question = |row: &String| {
        let text = row.trim_start().strip_prefix("/btw")?;
        (text.is_empty() || text.starts_with(' ')).then(|| text.trim().to_string())
    };
    let questions = rows[..asked].iter().map(question);
    let question = questions.collect::<Option<Vec<_>>>()?.pop()?;

    let end = rows.iter().rposition(|row| !row.is_empty())? + 1;
    // It takes two rows in a narrow terminal.
    let keys = rows[..end].iter().rposition(String::is_empty)? + 1;
    if keys <= asked {
        return None;
    }
    let below: Vec<&str> = rows[keys..end].iter().map(|row| row.trim()).collect();
    let below = below.join(" ");
    if !below.ends_with("esc to close") {
        return None;
    }
    let answering = !below.contains("c to copy");
    let mut cut = below.contains("to scroll");

    let mut texts: Vec<String> = Vec::new();
    let mut before: Option<&str> = None;
    let mut left = None;
    for row in &rows[asked..keys] {
        // At the right end when there is more above or below.
        let is_at_end = row.chars().count() + 3 >= width;
        let row = match row.strip_suffix(['↑', '↓']).filter(|_| is_at_end) {
            Some(row) => {
                cut = true;
                row.trim_end()
            }
            None => row,
        };
        let text = row.trim_start();
        let thinks = || {
            let word = text.trim_start_matches(|c: char| !c.is_alphanumeric());
            answering && word.starts_with("Answering")
        };
        if text.is_empty() || thinks() {
            if texts.last().is_some_and(|last| !last.is_empty()) {
                texts.push(String::new());
            }
            before = None;
            continue;
        }
        let left = *left.get_or_insert(indent(row));
        match texts.last_mut() {
            Some(last) if before.is_some_and(|before| goes_on(before, row, width)) => {
                last.push(' ');
                last.push_str(text);
            }
            _ => texts.push(" ".repeat(indent(row).saturating_sub(left)) + text),
        }
        before = Some(row);
    }
    let mut hasher = DefaultHasher::new();
    ("side question", &question).hash(&mut hasher);
    Some(SideQuestion {
        id: format!("{:016x}", hasher.finish()),
        question,
        answer: texts.join("\n").trim_end().to_string(),
        answering,
        cut,
        open: true,
    })
}

/// What is known about the panel of one session.
#[derive(Default)]
pub(super) struct Side {
    look_at: Option<Instant>,
    /// Since when it stands there like this.
    shown: Option<(SideQuestion, Instant)>,
    /// It was not there the last time. Once may be half a screen.
    missing: bool,
    /// The app has closed this one, and nobody has put it away in the chat.
    kept: Option<SideQuestion>,
}

/// A panel that nobody closes.
pub(super) struct LeftOpen {
    pub session: String,
    pub question: String,
    /// Somebody may still read there, so it needs a reason.
    pub may_be_read: bool,
}

impl Side {
    /// Claude drew something.
    pub fn drew(&mut self, bytes: &[u8], now: Instant) {
        let may_be_there = || {
            let top = memchr::memmem::find(bytes, TOP.as_bytes());
            top.is_some() || self.shown.is_some()
        };
        if self.look_at.is_none() && may_be_there() {
            self.look_at = Some(now + DRAWN);
        }
    }

    /// Whether the screen should be looked at now.
    pub fn is_due(&mut self, now: Instant) -> bool {
        self.look_at.take_if(|at| now >= *at).is_some()
    }

    /// Whether time changes anything here.
    pub fn is_busy(&self) -> bool {
        self.look_at.is_some() || self.shown.is_some()
    }

    pub fn saw(&mut self, rows: &[String], now: Instant) {
        match read(rows) {
            Some(side) => {
                self.missing = false;
                self.kept = None;
                if self.shown.as_ref().is_none_or(|(known, _)| *known != side) {
                    self.shown = Some((side, now));
                }
            }
            None if self.shown.is_some() && !self.missing => {
                self.missing = true;
                self.look_at = Some(now + DRAWN);
            }
            None => {
                self.missing = false;
                self.shown = None;
            }
        }
    }

    pub fn now(&self) -> Option<SideQuestion> {
        let shown = self.shown.as_ref().map(|(side, _)| side);
        shown.or(self.kept.as_ref()).cloned()
    }

    fn closed(&mut self, kept: Option<SideQuestion>) {
        *self = Self {
            kept: kept.map(|side| SideQuestion {
                open: false,
                ..side
            }),
            ..Self::default()
        };
    }

    /// The complete answer that has stood there for long enough. Asks again
    /// after the same time.
    pub fn left_open(&mut self, is_watched: bool, now: Instant) -> Option<(String, bool)> {
        let (side, since) = self.shown.as_mut()?;
        let patience = if is_watched { WATCHED } else { ALONE };
        if side.answering || now < *since + patience {
            return None;
        }
        *since = now;
        Some((side.id.clone(), is_watched || side.cut))
    }
}

impl ClaudeSessions {
    /// What the terminal shows right now.
    fn side_on_screen(&self, id: &str) -> Option<SideQuestion> {
        if self.hub.other_agent(id).is_some() {
            return None;
        }
        read(&self.hub.screen(id)?)
    }

    /// Before the app types: make way for the input box. The answer stays in
    /// the chat. Fails while Claude still answers.
    pub(super) async fn leave_side_question(
        &self,
        id: &str,
        running: &Running,
    ) -> Result<(), String> {
        let Some(side) = self.side_on_screen(id) else {
            return Ok(());
        };
        if side.answering {
            return Err(WAITING_FOR_ANSWER.to_string());
        }
        match self.close_side(id, running, &side.id, true).await {
            // Somebody was faster.
            Err(why) if why == QUESTION_CHANGED => Ok(()),
            done => done,
        }
    }

    async fn close_side(
        &self,
        id: &str,
        running: &Running,
        question: &str,
        stays_in_chat: bool,
    ) -> Result<(), String> {
        // Nobody types meanwhile.
        let _input = running.input.lock().await;
        let shown = || self.side_on_screen(id).filter(|side| side.id == question);
        let side = shown().ok_or(QUESTION_CHANGED)?;
        running.pty.write(CLOSE).await?;
        let deadline = Instant::now() + GONE_WAIT;
        while shown().is_some() {
            if Instant::now() >= deadline {
                return Err(WAITING_FOR_ANSWER.to_string());
            }
            tokio::time::sleep(POLL).await;
        }
        let kept = stays_in_chat.then_some(side);
        self.hub.side(id, |side| side.closed(kept));
        Ok(())
    }

    /// A person is done with it, wherever it still shows. `None` when
    /// `question` is another kind of question.
    pub(super) async fn put_side_away(
        &self,
        id: &str,
        question: &str,
    ) -> Option<Result<(), String>> {
        let side = self.hub.side(id, |side| side.now())??;
        if side.id != question {
            return None;
        }
        if side.open {
            let running = self.running(id)?;
            match self.close_side(id, &running, question, false).await {
                Err(why) if why == QUESTION_CHANGED => {}
                done => return Some(done),
            }
        }
        self.hub.side(id, |side| side.closed(None));
        Some(Ok(()))
    }

    /// Close the panels that everybody has left.
    pub(super) fn close_left_open(self: &Arc<Self>, now: Instant) {
        for left in self.hub.left_open(now) {
            let sessions = self.clone();
            tokio::spawn(async move { sessions.close_one(left).await });
        }
    }

    async fn close_one(self: Arc<Self>, left: LeftOpen) {
        let LeftOpen {
            session, question, ..
        } = &left;
        if left.may_be_read && !self.something_waits(session).await {
            return;
        }
        let Some(running) = self.running(session) else {
            return;
        };
        // Whoever has the turn closes it, too.
        let Ok(_turn) = running.turn.try_lock() else {
            return;
        };
        if self
            .close_side(session, &running, question, true)
            .await
            .is_ok()
        {
            tracing::info!(target: "owlroom::pty", chat_session_id = %session, "closed the side question");
        }
    }

    /// Whether Claude's own queue holds anything, for this session.
    async fn something_waits(self: &Arc<Self>, id: &str) -> bool {
        let Some(host) = self.host() else {
            return false;
        };
        let (sessions, id) = (self.clone(), id.to_string());
        let look = move || sessions.chats.something_waits(&*host, &id);
        tokio::task::spawn_blocking(look).await.unwrap_or(false)
    }
}

#[cfg(test)]
#[path = "side_question_tests.rs"]
mod tests;
