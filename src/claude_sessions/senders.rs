//! Finds out who sent a prompt.
//!
//! Claude's `UserPromptSubmit` hook says what it received, not from whom. It
//! runs right after Enter, also for a prompt that waits in Claude's queue. So
//! each Enter is kept for a moment together with what was on the input line,
//! and the hook is matched to it. The line is only compared, never stored.
//! When two people come into question, nobody is named.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::history::{MAX_PROMPT_CHARS, clean_prompt};
use super::screen::dense;
use super::{Moment, Viewer};

/// How long after Enter its hook may arrive.
const HOOK_WINDOW: Duration = Duration::from_secs(10);
const MAX_LINE_BYTES: usize = 64 * 1024;
const MAX_SENDS: usize = 32;

/// What a key does to the input line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Key {
    Text(u8),
    Erase,
    /// Ctrl+C empties the line.
    Clear,
    /// Ctrl+U: one row of the terminal.
    EraseRow,
    Escape,
    /// Cursor keys, completion and the like: the text is no longer known.
    Edit,
    Enter,
    /// Shift+Tab: another permission mode. The line stays as it is.
    NextMode,
}

/// What the keys go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Keyboard {
    Prompt,
    /// Claude asked something.
    Question,
    /// Claude is starting and may show a warning or a question.
    Start,
}

/// The input line as far as the keys tell. Everyone types into the same one.
#[derive(Debug, Clone, Default)]
struct Line {
    text: Vec<u8>,
    unknown: bool,
}

impl Line {
    fn key(&mut self, key: Key, row: usize) {
        match key {
            Key::Text(byte) if self.text.len() < MAX_LINE_BYTES => self.text.push(byte),
            Key::Text(_) | Key::Enter | Key::NextMode => {}
            Key::Erase if self.text.len() >= MAX_LINE_BYTES => self.unknown = true,
            Key::Erase => while self.text.pop().is_some_and(|byte| byte & 0xc0 == 0x80) {},
            Key::Clear => *self = Self::default(),
            // Without text it only interrupts Claude.
            Key::Escape => self.unknown |= !self.text.is_empty(),
            Key::EraseRow if self.text.is_empty() => self.unknown = false,
            Key::EraseRow => self.erase_row(row),
            Key::Edit => self.unknown = true,
        }
    }

    /// `row` is how much fits next to each other. Words wrap early, so count
    /// a bit less: a draft must not look shorter than it is.
    fn erase_row(&mut self, row: usize) {
        let line = self.text.iter().rposition(|byte| *byte == b'\n');
        let start = line.map_or(0, |at| at + 1);
        let row = (row * 3 / 4).max(1);
        match self.text.len() - start {
            0 => drop(self.text.pop()),
            long => self.text.truncate(start + (long - 1) / row * row),
        }
    }

    /// Whether Enter would send something a person typed.
    fn is_waiting(&self) -> bool {
        self.unknown || !self.text.is_empty()
    }

    /// A backslash makes Enter a new line.
    fn goes_on(&mut self) -> bool {
        let goes_on = self.text.pop_if(|byte| *byte == b'\\').is_some();
        if goes_on {
            self.text.push(b'\n');
        }
        goes_on
    }
}

struct Send {
    viewer: Viewer,
    at: Moment,
    /// What was sent, without whitespace. `None` when it can't be known.
    text: Option<String>,
    /// Pressed while Claude asked something: an answer, not a prompt.
    answer: bool,
    /// Sent through the app, which knows the text. Claude may take long to
    /// start with it.
    by_app: bool,
}

impl Send {
    fn same_person(&self, other: &Self) -> bool {
        (&self.viewer.name, &self.viewer.role) == (&other.viewer.name, &other.viewer.role)
    }

    /// `prompt` is dense; `cut` when only its beginning is known.
    fn sent_exactly(&self, prompt: &str, cut: bool) -> bool {
        self.text.as_deref().is_some_and(|text| match cut {
            true => text.starts_with(prompt),
            false => text == prompt,
        })
    }

    /// Whether this Enter can have sent `prompt`, although the line looks
    /// different: a completed name, a way to type we don't follow.
    fn may_have_sent(&self, prompt: &str) -> bool {
        !self.answer
            && !self.by_app
            && match self.text.as_deref().and_then(|text| text.chars().next()) {
                // Most commands and all shell lines never become a prompt.
                Some('/') => prompt.starts_with('/'),
                Some('!') => false,
                _ => true,
            }
    }
}

/// The input line of one session and the Enters whose prompt is still to come.
#[derive(Default)]
pub(super) struct Senders {
    line: Line,
    sends: VecDeque<Send>,
    typed_at: Option<Instant>,
    /// Prompts sent by the app that Claude has reported.
    pub(super) taken: u64,
    /// Columns of the terminal.
    pub(super) row: usize,
}

impl Senders {
    pub(super) fn key(&mut self, key: Key, viewer: &Viewer, at: Keyboard, now: Moment) {
        if key == Key::NextMode {
            return;
        }
        let answer = at == Keyboard::Question;
        self.typed_at = Some(now.at);
        if key != Key::Enter {
            // These pick a choice, and leave no text behind.
            let picks = matches!(key, Key::Edit) || matches!(key, Key::Text(b'0'..=b'9'));
            if at != Keyboard::Prompt && picks && !self.line.is_waiting() {
                return;
            }
            return self.line.key(key, self.row);
        }
        if !self.line.unknown && self.line.goes_on() {
            return;
        }
        let line = std::mem::take(&mut self.line);
        let text = comparable(&String::from_utf8_lossy(&line.text));
        self.push(Send {
            viewer: viewer.clone(),
            at: now,
            text: (!line.unknown && !text.is_empty()).then_some(text),
            answer,
            by_app: false,
        });
    }

    /// Whether text that somebody typed waits for Enter. Rather too often
    /// than not: Enter would send it.
    pub(super) fn has_draft(&self) -> bool {
        self.line.is_waiting()
    }

    /// Forget it unless a key came within `quiet`.
    pub(super) fn forget_draft(&mut self, quiet: Duration) -> bool {
        let is_old = self.typed_at.is_none_or(|at| at.elapsed() >= quiet);
        if is_old {
            self.line = Line::default();
        }
        is_old
    }

    /// The last prompt of the app did not get through.
    pub(super) fn not_sent(&mut self) {
        if let Some(last) = self.sends.iter().rposition(|send| send.by_app) {
            self.sends.remove(last);
        }
    }

    /// The app is about to send `prompt` for `viewer`.
    pub(super) fn sending(&mut self, prompt: &str, viewer: &Viewer, now: Moment) {
        self.push(Send {
            viewer: viewer.clone(),
            at: now,
            text: Some(comparable(prompt)),
            answer: false,
            by_app: true,
        });
    }

    fn push(&mut self, send: Send) {
        self.sends
            .retain(|old| old.by_app || in_window(old, send.at));
        if self.sends.len() == MAX_SENDS {
            self.sends.pop_front();
        }
        self.sends.push_back(send);
    }

    /// Claude received `prompt`: who sent it, and when.
    pub(super) fn take(&mut self, prompt: &str, now: Moment) -> Option<(Viewer, Moment)> {
        let found = self.exactly(prompt, now);
        let prompt = &comparable(prompt);
        let line = comparable(&String::from_utf8_lossy(&self.line.text));
        if found.is_none() && !line.is_empty() && prompt.contains(&line) {
            // It was sent in a way we did not see. Without its text it may as
            // well be Claude waking up while somebody types.
            self.line = Line::default();
        }
        let found = found.or_else(|| self.only_one_who_may_have_sent(prompt))?;
        let send = self.sends.remove(found)?;
        self.taken += u64::from(send.by_app);
        Some((send.viewer, send.at))
    }

    /// The same for an agent that says what it received twice: before it
    /// begins, and once more later.
    pub(super) fn ahead(&mut self, prompt: &str, now: Moment) -> Option<(Viewer, Moment)> {
        let found = self.exactly(prompt, now);
        let found = found.or_else(|| self.only_one_who_may_have_sent(&comparable(prompt)))?;
        let send = &self.sends[found];
        Some((send.viewer.clone(), send.at))
    }

    /// The newest: an older one with the same words was not a prompt, or its
    /// own hook is on the way and will find it.
    fn exactly(&mut self, prompt: &str, now: Moment) -> Option<usize> {
        self.sends
            .retain(|send| send.by_app || in_window(send, now));
        let cut = prompt.chars().count() >= MAX_PROMPT_CHARS;
        let prompt = &comparable(prompt);
        let exact = |send: &Send| send.sent_exactly(prompt, cut);
        self.sends.iter().rposition(exact)
    }

    fn only_one_who_may_have_sent(&self, prompt: &str) -> Option<usize> {
        let newest = self.sends.iter().rposition(|s| s.may_have_sent(prompt))?;
        let mut able = self.sends.iter().filter(|s| s.may_have_sent(prompt));
        able.all(|send| send.same_person(&self.sends[newest]))
            .then_some(newest)
    }
}

fn in_window(send: &Send, now: Moment) -> bool {
    now.at.saturating_duration_since(send.at.at) <= HOOK_WINDOW
}

fn comparable(text: &str) -> String {
    dense(&clean_prompt(text)).trim_end_matches('…').to_string()
}

#[cfg(test)]
#[path = "senders_tests.rs"]
mod tests;
