//! The questions that Claude asks in its terminal only: whether to trust a
//! folder, about bypassed permissions, a browser extension. No hook tells
//! about them, so they are read from the screen, and answered with the keys
//! that a person would press. What isn't understood for sure is not shown.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use serde::Serialize;
use tokio::time::Instant;

use super::input_box::InputBox;
use super::manager::{ClaudeSessions, Running};
use super::{NOT_FOUND, Viewer, is_invisible_format};

/// The question is over or not what the person saw. Nothing was confirmed.
pub const QUESTION_CHANGED: &str = "QUESTION_CHANGED";
/// What may run on a computer is up to whoever owns it.
pub const HOST_DECIDES: &str = "Only the person whose computer runs Claude can answer this.";

const DOWN: &[u8] = b"\x1b[B";
const UP: &[u8] = b"\x1b[A";
const POLL: Duration = Duration::from_millis(25);
/// How long Claude may take to move its mark.
const MOVE_WAIT: Duration = Duration::from_secs(1);
/// The mark has to stay this long before Enter.
const BEFORE_ENTER: Duration = Duration::from_millis(60);
/// Until it is gone, nobody else can answer the next one by mistake.
const GONE_WAIT: Duration = Duration::from_secs(2);

/// A line above a question is at least this long.
const MIN_LINE: usize = 5;
const MAX_OPTIONS: usize = 20;
/// A message that Claude Code holds until a person allows it. It has keys of
/// its own under it.
const HELD_MESSAGE: &str = "Held message from another session";
/// After `/model <name>`, when Claude has to read the conversation again with
/// the other model. It has the name of that one in it.
const SWITCH_MODEL: &str = "Switch model?";
/// Words of questions about what Claude may do on the host's computer.
const ABOUT_TRUST: [&str; 3] = ["trust", "bypass permissions", "browser"];

/// What to call it. It doesn't say who may answer: see
/// [`ClaudeSessions::may_decide`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    /// What Claude may do on this computer.
    Trust,
    Other,
}

/// A question Claude asks before it takes prompts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ClaudeQuestion {
    pub id: String,
    pub kind: QuestionKind,
    pub title: String,
    pub lines: Vec<String>,
    /// The folder it is about. It is not in `lines` then.
    pub path: Option<String>,
    pub options: Vec<String>,
}

impl ClaudeQuestion {
    /// Later in a session, too: about a folder, a message that another
    /// session sent, or a model that somebody chose. Nobody opened it.
    pub(super) fn comes_by_itself(&self) -> bool {
        self.path.is_some() || [HELD_MESSAGE, SWITCH_MODEL].contains(&self.title.as_str())
    }
}

/// A question and the option that Enter would take.
#[derive(Debug, PartialEq, Eq)]
struct Shown {
    question: ClaudeQuestion,
    at: usize,
}

impl Shown {
    /// `rows` is the screen from the top, `folder` the one Claude runs in.
    fn read(rows: &[String], folder: &str) -> Option<Self> {
        if InputBox::is_in(rows) {
            return None;
        }
        let end = rows.iter().rposition(|row| !row.trim().is_empty())?;
        let keys = rows[end].trim().to_lowercase();
        let confirms = keys.starts_with("enter to confirm");
        if !confirms && !keys.ends_with("esc to cancel") {
            return None;
        }
        let top = rows[..end].iter().rposition(|row| is_line(row))?;
        let width = rows[top].chars().count();
        let rows = &rows[top + 1..end];
        if rows.iter().any(|row| {
            row.chars()
                .any(|c| c.is_control() || is_invisible_format(c))
        }) {
            return None;
        }
        // The lines around a text say nothing.
        let is_blank = |row: &String| row.trim().chars().all(|c| c == '╌');
        let paragraphs: Vec<&[String]> = rows
            .split(is_blank)
            .filter(|rows| !rows.is_empty())
            .collect();
        let (choices, [title, texts @ ..]) = paragraphs.split_last()? else {
            return None;
        };
        let (hint, choices) = choices.split_at(before_options(choices)?);
        let (options, at) = options_in(choices, width)?;
        let options = without_numbers(options);
        // What stands right under the title is no part of it.
        let mut under = joined(title, width).into_iter();
        let title = under.next()?;
        let as_known = if confirms {
            hint.is_empty()
        } else {
            title == HELD_MESSAGE
        };
        if !as_known {
            return None;
        }
        let (mut path, mut lines) = (None, under.collect::<Vec<_>>());
        for rows in texts
            .iter()
            .copied()
            .chain([hint])
            .filter(|rows| !rows.is_empty())
        {
            match path_in(rows, folder).filter(|_| path.is_none()) {
                Some(found) => path = Some(found),
                None => lines.extend(joined(rows, width)),
            }
        }
        let about_trust = |text: &String| {
            let text = text.to_lowercase();
            ABOUT_TRUST.iter().any(|words| text.contains(words))
        };
        let trust = [&title].into_iter().chain(&lines).chain(&options);
        let kind = match trust.into_iter().any(about_trust) {
            true => QuestionKind::Trust,
            false => QuestionKind::Other,
        };
        let mut question = ClaudeQuestion {
            id: String::new(),
            kind,
            title,
            lines,
            path,
            options,
        };
        let mut hasher = DefaultHasher::new();
        question.hash(&mut hasher);
        question.id = format!("{:016x}", hasher.finish());
        Some(Self { question, at })
    }
}

/// What the question on this screen is, in one line.
pub(super) fn title_on(rows: &[String]) -> Option<String> {
    Shown::read(rows, "").map(|shown| shown.question.title)
}

/// What a list of choices on this screen is about, whichever it is.
pub(super) fn list_on(rows: &[String]) -> Option<String> {
    let is_choice = |row: &String| {
        let row = row.trim_start();
        let text = row.strip_prefix('❯').unwrap_or(row).trim_start();
        let after = text.trim_start_matches(|c: char| c.is_ascii_digit());
        after.len() < text.len() && after.starts_with('.')
    };
    let marked = |row: &String| row.trim_start().starts_with('❯') && is_choice(row);
    let at = rows.iter().rposition(marked)?;
    let above = rows[..at].iter().rev();
    let mut above = above.filter(|row| !row.trim().is_empty() && !is_choice(row));
    let title = above.next()?.trim();
    (!InputBox::is_in(rows) && !is_line(title)).then(|| title.to_string())
}

/// The line above a question goes across the whole screen.
fn is_line(row: &str) -> bool {
    row.chars().count() >= MIN_LINE && row.chars().all(|c| c == '─' || c == '▔')
}

pub(super) fn indent(row: &str) -> usize {
    row.chars().take_while(|c| *c == ' ').count()
}

/// Whether the next word had no room at the end of `before`, so that its text
/// goes on in `row`.
pub(super) fn goes_on(before: &str, row: &str, width: usize) -> bool {
    let word = row.trim().split(' ').next().unwrap_or_default();
    // As much space on the right as on the left.
    let room = width.saturating_sub(before.chars().count() + indent(before) + 1);
    word.chars().count() >= room
}

/// How many rows over the options belong to the text: they start further left.
fn before_options(rows: &[String]) -> Option<usize> {
    let marked = rows.iter().find(|row| row.trim_start().starts_with("❯ "))?;
    let mark = indent(marked);
    let is_option = |row: &String| indent(row) > mark || std::ptr::eq(row, marked);
    rows.iter().position(is_option)
}

/// Some lists are numbered, for the keys of the terminal.
fn without_numbers(options: Vec<String>) -> Vec<String> {
    let texts = options.iter().zip(1..).map(|(option, nth): (_, usize)| {
        let text = option.strip_prefix(&format!("{nth}. "))?.trim();
        (!text.is_empty()).then(|| text.to_string())
    });
    texts.collect::<Option<_>>().unwrap_or(options)
}

/// The options, and which one is marked. All start in the same column.
fn options_in(rows: &[String], width: usize) -> Option<(Vec<String>, usize)> {
    let mut marked = rows.iter().enumerate().filter_map(|(nth, row)| {
        let after = row.trim_start().strip_prefix("❯ ")?;
        Some((
            nth,
            row.chars().count() - after.trim_start().chars().count(),
        ))
    });
    let ((at, column), None) = (marked.next()?, marked.next()) else {
        return None;
    };
    let options = rows.iter().enumerate().map(|(nth, row)| {
        // A row this long may go on in the next one.
        let whole = row.chars().count() + column < width;
        let text: String = row.chars().skip(column).collect();
        (whole && (nth == at || indent(row) == column)).then_some(text)
    });
    let options: Vec<String> = options.collect::<Option<_>>()?;
    let distinct = (1..options.len()).all(|n| !options[..n].contains(&options[n]));
    (distinct && (2..=MAX_OPTIONS).contains(&options.len())).then_some((options, at))
}

/// The texts of a paragraph: a row that ends where the next word had no room
/// goes on in the next row.
fn joined(rows: &[String], width: usize) -> Vec<String> {
    let mut texts: Vec<String> = Vec::new();
    for (nth, row) in rows.iter().enumerate() {
        let text = row.trim();
        let before = nth.checked_sub(1).map(|before| &rows[before]);
        match texts.last_mut() {
            Some(last) if before.is_some_and(|before| goes_on(before, row, width)) => {
                last.push(' ');
                last.push_str(text);
            }
            _ => texts.push(text.to_string()),
        }
    }
    texts
}

/// A folder that stands alone, maybe behind a bar.
fn path_in(rows: &[String], folder: &str) -> Option<String> {
    let parts: Vec<&str> = rows
        .iter()
        .map(|row| row.trim().trim_start_matches(['│', '┃', '|']).trim_start())
        .collect();
    let first = parts.first()?.as_bytes();
    let drive = first.len() > 2 && first[0].is_ascii_alphabetic() && first[1] == b':';
    if !drive && !matches!(first.first(), Some(b'/' | b'\\' | b'~')) {
        return None;
    }
    if let [path] = parts[..] {
        return Some(path.to_string());
    }
    // Cut at the end of the row or at a space: only who knows it can tell.
    // Not the disk, which may take long to answer.
    let whole = ["", " "].map(|between| parts.join(between));
    whole.into_iter().find(|path| path == folder)
}

impl ClaudeSessions {
    /// Whether this viewer may give a session keys and answers now. All that
    /// Claude asks before it takes prompts is up to the host: a new kind of
    /// question must not be answered by others because nobody knew its words.
    pub(super) fn may_decide(&self, id: &str, is_local: bool) -> bool {
        is_local
            || self.host().is_some_and(|host| !host.has_its_own_person())
            || self.hub.has_begun(id)
    }

    fn shown_question(&self, id: &str) -> Option<Shown> {
        let running = self.running(id)?;
        if self.hub.other_agent(id).is_some() {
            // Its questions are answered in its terminal.
            return None;
        }
        Shown::read(&self.hub.screen(id)?, &running.folder)
    }

    /// The question on the screen of a running session.
    pub(super) fn question(&self, id: &str) -> Option<ClaudeQuestion> {
        self.shown_question(id).map(|shown| shown.question)
    }

    /// Choose `option` the way a person would: arrow keys until Claude's mark
    /// stands at it, then Enter. Fails with [`QUESTION_CHANGED`] without
    /// Enter when the mark isn't seen there.
    pub async fn answer_question(
        &self,
        id: &str,
        viewer: &Viewer,
        question_id: &str,
        option: &str,
    ) -> Result<(), String> {
        if !self.may_send(id, viewer) {
            return Err(NOT_FOUND.to_string());
        }
        if let Some(done) = self.put_side_away(id, question_id).await {
            return done;
        }
        let running = self.running(id).ok_or(QUESTION_CHANGED)?;
        // Nobody types meanwhile.
        let _input = running.input.lock().await;
        let mut shown = self.same_question(id, question_id)?;
        if !self.may_decide(id, viewer.is_local()) {
            return Err(HOST_DECIDES.to_string());
        }
        let options = &shown.question.options;
        let wanted = options.iter().position(|text| text == option);
        let wanted = wanted.ok_or(QUESTION_CHANGED)?;
        // Each key brings it nearer, or the list goes some other way.
        while shown.at != wanted {
            let key = if shown.at < wanted { DOWN } else { UP };
            let next = self.after_key(id, question_id, &running, key, shown.at);
            let next = next.await?;
            if next.at.abs_diff(wanted) >= shown.at.abs_diff(wanted) {
                return Err(QUESTION_CHANGED.to_string());
            }
            shown = next;
        }
        tokio::time::sleep(BEFORE_ENTER).await;
        if self.same_question(id, question_id)?.at != wanted {
            return Err(QUESTION_CHANGED.to_string());
        }
        if !self.may_send(id, viewer) {
            return Err(NOT_FOUND.to_string());
        }
        running.pty.write(b"\r").await?;
        let deadline = Instant::now() + GONE_WAIT;
        while self.same_question(id, question_id).is_ok() && Instant::now() < deadline {
            tokio::time::sleep(POLL).await;
        }
        Ok(())
    }

    fn same_question(&self, id: &str, question_id: &str) -> Result<Shown, String> {
        self.shown_question(id)
            .filter(|shown| shown.question.id == question_id)
            .ok_or_else(|| QUESTION_CHANGED.to_string())
    }

    /// The question once the mark has left `from`.
    async fn after_key(
        &self,
        id: &str,
        question_id: &str,
        running: &Running,
        key: &[u8],
        from: usize,
    ) -> Result<Shown, String> {
        running.pty.write(key).await?;
        let deadline = Instant::now() + MOVE_WAIT;
        loop {
            tokio::time::sleep(POLL).await;
            // In the middle of a redraw it may not be whole.
            match self.same_question(id, question_id) {
                Ok(shown) if shown.at != from => return Ok(shown),
                other if Instant::now() >= deadline => {
                    other?;
                    return Err(QUESTION_CHANGED.to_string());
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "question_tests.rs"]
mod tests;
