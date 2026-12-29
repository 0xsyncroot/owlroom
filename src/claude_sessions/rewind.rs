//! Going back to an earlier point of the conversation. Only Claude itself can
//! do it, with the list that `/rewind` opens in its terminal. So that list is
//! read from the screen and gets the keys that a person would press. Nothing
//! is chosen unless Claude shows the message that was asked for.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::attachments::Prompt;
use super::chat::{Point, Points};
use super::manager::{ClaudeSessions, Running};
use super::mode::STILL_WORKING;
use super::prompt::{MANY_MESSAGES, TURN_WAIT};
use super::question::HOST_DECIDES;
use super::screen::dense;
use super::{ActivityState, NOT_FOUND, Viewer};

const UP: &[u8] = b"\x1b[A";
const ESCAPE: &[u8] = b"\x1b";
const POLL: Duration = Duration::from_millis(10);
/// How long Claude may take to open its list, or to go on to the next page.
const PAGE_WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 5 });
/// How long it may take to move its mark. At the first message it stays.
const MOVE_WAIT: Duration = Duration::from_secs(1);
/// Files may have to be written.
const DONE_WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 20 });
/// The message comes back into the input box right after that.
const BOX_WAIT: Duration = Duration::from_secs(1);

/// Its list has no such message, or it can't be told from another one.
pub const NOT_IN_LIST: &str = "Claude's own list does not show this message. \
                               Open the list in the terminal and choose it there.";
pub const NO_LIST: &str = "Claude did not open its list. Look at the terminal.";
pub const NO_FILES: &str = "Claude changed no files since this message.";
pub const DID_NOT_GO: &str = "Claude did not go back. Look at the terminal.";

/// What goes back to how it was before the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Restore {
    Talk,
    TalkAndFiles,
    Files,
}

impl Restore {
    /// How Claude calls it, the one to take first. It offers files only when
    /// it has changed some.
    fn names(self) -> &'static [&'static str] {
        match self {
            Self::Talk => &["Restore conversation"],
            Self::TalkAndFiles => &["Restore code and conversation", "Restore conversation"],
            Self::Files => &["Restore code"],
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct WentBack {
    /// The message, to be changed and sent again. Empty when only files went
    /// back.
    pub text: String,
}

/// A page of what `/rewind` opens.
#[derive(Debug, PartialEq, Eq)]
enum Page {
    /// The messages, and the row of the one that is marked.
    List { marked: Option<String> },
    /// What to do about the message, whose first row this is.
    Choice {
        message: String,
        options: Vec<(char, String)>,
    },
}

impl Page {
    fn read(rows: &[String]) -> Option<Self> {
        // A message in the list may say the same word.
        let (begins, heading) = (0..rows.len()).rev().find_map(|at| {
            let next = &rows[(at + 1).min(rows.len())..rows.len().min(at + 8)];
            let heading = dense(&next.concat());
            let is_title = rows[at].trim() == "Rewind" && heading.contains("tothepointbefore");
            is_title.then_some((at + 1, heading))
        })?;
        let rows = &rows[begins..];
        if !heading.contains("beforeyousentthismessage") {
            let mut marked = rows.iter().filter_map(|row| row.trim().strip_prefix('❯'));
            let marked = marked.next().map(|text| text.trim().to_string());
            return Some(Self::List { marked });
        }
        let quoted = |row: &String| Some(row.trim().strip_prefix('│')?.trim().to_string());
        let options = rows.iter().filter_map(|row| {
            let row = row.trim_start_matches([' ', '❯', '↓', '↑']);
            let (key, name) = row.split_once(". ")?;
            let mut key = key.chars();
            let digit = key.next().filter(char::is_ascii_digit)?;
            key.next().is_none().then(|| (digit, name.trim().into()))
        });
        Some(Self::Choice {
            message: rows.iter().find_map(quoted)?,
            options: options.collect(),
        })
    }
}

/// Whether a row of Claude's shows the start of `text`.
fn is_row_of(row: &str, text: &str) -> bool {
    let (mut row, text) = (dense(row), dense(text));
    // The app shows pictures next to the message, not in it.
    while let Some(rest) = row.strip_prefix("[Image#")
        && !text.starts_with("[Image#")
        && let Some((_, rest)) = rest.split_once(']')
    {
        row = rest.to_string();
    }
    match row.strip_suffix('…') {
        _ if row == text => true,
        Some(start) => !start.is_empty() && text.starts_with(start),
        None => false,
    }
}

impl ClaudeSessions {
    /// Where `id` can go back to.
    pub async fn rewind_points(self: &Arc<Self>, id: &str) -> Result<Points, String> {
        let (sessions, id) = (self.clone(), id.to_string());
        let look = move || {
            let host = sessions.host().ok_or(NOT_FOUND)?;
            sessions.chats.points(&*host, &id)
        };
        let points = tokio::task::spawn_blocking(look).await;
        points.map_err(|e| e.to_string())?
    }

    /// Go back to before the message `point`.
    pub async fn rewind(
        self: &Arc<Self>,
        id: &str,
        by: &Viewer,
        point: &str,
        what: Restore,
    ) -> Result<WentBack, String> {
        if !self.may_send(id, by) {
            return Err(NOT_FOUND.to_string());
        }
        // It may write files on the computer.
        if !by.is_local() {
            return Err(HOST_DECIDES.to_string());
        }
        let running = self.running(id).ok_or(NOT_FOUND)?;
        self.has_nothing_to_do(id)?;
        let line = self.chats.line(id);
        let place = tokio::time::timeout(TURN_WAIT, line.lock()).await;
        let _place = place.map_err(|_| MANY_MESSAGES)?;
        let turn = tokio::time::timeout(TURN_WAIT, running.turn.lock()).await;
        let _turn = turn.map_err(|_| MANY_MESSAGES)?;

        let points = self.rewind_points(id).await?.found;
        let at = points.iter().position(|one| one.id == point);
        let at = at.ok_or(NOT_IN_LIST)?;
        let chats = self.clone();
        let of = id.to_string();
        let written = move || chats.chats.written_to(&of);
        let written = tokio::task::spawn_blocking(written).await;
        let written = written.map_err(|e| e.to_string())?;

        let line = self.empty_line(id, &running).await?;
        self.has_nothing_to_do(id)?;
        let gone = self.go_back(id, &running, by, &points[..=at], what).await;
        if let Err(why) = gone {
            self.leave_list(id, &running).await?;
            self.put_back(&running, line).await;
            return Err(why);
        }
        let mut back = WentBack::default();
        if what != Restore::Files {
            back.text = points[at].text.clone();
            // The other way round it would come back when Claude rests.
            running.signs.only_here();
            self.take_out_of_box(id, &running, &back.text).await?;
            let (chats, of, point) = (self.clone(), id.to_string(), point.to_string());
            let cut = move || {
                if let Some(written) = written {
                    chats.chats.went_back(&of, &point, written);
                }
            };
            let cut = tokio::task::spawn_blocking(cut).await;
            cut.map_err(|e| e.to_string())?;
        }
        self.put_back(&running, line).await;
        self.touched(id);
        self.did(id, "rewind", &points[at].text, Some(by));
        Ok(back)
    }

    fn has_nothing_to_do(&self, id: &str) -> Result<(), String> {
        self.nothing_open(id)?;
        let is_busy = self
            .get(id)
            .is_some_and(|s| s.state == ActivityState::Running);
        match is_busy {
            true => Err(STILL_WORKING.to_string()),
            false => Ok(()),
        }
    }

    fn page(&self, id: &str) -> Option<Page> {
        Page::read(&self.hub.screen(id)?)
    }

    /// `points` ends with the wanted one.
    async fn go_back(
        &self,
        id: &str,
        running: &Running,
        by: &Viewer,
        points: &[Point],
        what: Restore,
    ) -> Result<(), String> {
        let (wanted, newer) = points.split_last().ok_or(NOT_IN_LIST)?;
        let command = Prompt::from("/rewind");
        let sent = self.paste_once_or_twice(id, running, &command, by).await;
        let is_list = |page: &Page| matches!(page, Page::List { marked: Some(_) });
        if self.wait_for(id, PAGE_WAIT, is_list).await.is_none() {
            return Err(sent.err().unwrap_or_else(|| NO_LIST.to_string()));
        }
        self.mark(id, running, &wanted.text, newer).await?;
        running.pty.write(b"\r").await?;
        let is_choice =
            |page: &Page| matches!(page, Page::Choice { options, .. } if !options.is_empty());
        let page = self.wait_for(id, PAGE_WAIT, is_choice).await;
        let Some(Page::Choice { message, options }) = page else {
            return Err(NO_LIST.to_string());
        };
        let begins = |row: &str| dense(&wanted.text).starts_with(&dense(row));
        if !is_row_of(&message, &wanted.text) && !begins(&message) {
            return Err(NOT_IN_LIST.to_string());
        }
        let key = what.names().iter().find_map(|name| {
            let option = options.iter().find(|(_, option)| option == name)?;
            Some(option.0)
        });
        let key = key.ok_or(match what {
            Restore::Files => NO_FILES,
            _ => DID_NOT_GO,
        })?;
        running.pty.write(key.to_string().as_bytes()).await?;
        let deadline = Instant::now() + DONE_WAIT;
        while self.page(id).is_some() || self.hub.input_box(id).is_none() {
            if Instant::now() >= deadline {
                return Err(DID_NOT_GO.to_string());
            }
            tokio::time::sleep(POLL).await;
        }
        Ok(())
    }

    /// Bring Claude's mark to the message `wanted`. Those in `newer` came
    /// after it, and stand between the end of the list and that one.
    async fn mark(
        &self,
        id: &str,
        running: &Running,
        wanted: &str,
        newer: &[Point],
    ) -> Result<(), String> {
        let mut same = 0;
        let mut below = None;
        loop {
            let row = self.one_up(id, running).await?.ok_or(NOT_IN_LIST)?;
            if is_row_of(&row, wanted) {
                let alike = newer.iter().filter(|one| is_row_of(&row, &one.text));
                let alike = alike.count();
                if same == alike {
                    return match alike > 0 && !is_next(below.as_deref(), newer) {
                        true => Err(NOT_IN_LIST.to_string()),
                        false => Ok(()),
                    };
                }
                same += 1;
            }
            below = Some(row);
        }
    }

    /// The row that is marked after one more key. `None` when that is still
    /// the same one.
    async fn one_up(&self, id: &str, running: &Running) -> Result<Option<String>, String> {
        let before = self.hub.screen(id);
        running.pty.write(UP).await?;
        let deadline = Instant::now() + MOVE_WAIT;
        let mut last = None;
        while Instant::now() < deadline {
            tokio::time::sleep(POLL).await;
            let now = self.hub.screen(id);
            // It may be in the middle of drawing.
            let is_whole = now == last;
            last = now;
            if !is_whole || last == before {
                continue;
            }
            match self.page(id) {
                Some(Page::List { marked: Some(row) }) => return Ok(Some(row)),
                Some(_) => {}
                None => return Err(NO_LIST.to_string()),
            }
        }
        Ok(None)
    }

    async fn wait_for(
        &self,
        id: &str,
        wait: Duration,
        is_it: impl Fn(&Page) -> bool,
    ) -> Option<Page> {
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            if let Some(page) = self.page(id).filter(&is_it) {
                return Some(page);
            }
            tokio::time::sleep(POLL).await;
        }
        None
    }

    /// Close what is still open of the list.
    async fn leave_list(&self, id: &str, running: &Running) -> Result<(), String> {
        let is_open = || self.page(id).is_some() || self.hub.input_box(id).is_none();
        // From the second page it goes to the first one.
        for _ in 0..3 {
            if !is_open() {
                break;
            }
            let before = self.hub.screen(id);
            running.pty.write(ESCAPE).await?;
            let deadline = Instant::now() + MOVE_WAIT;
            while self.hub.screen(id) == before && Instant::now() < deadline {
                tokio::time::sleep(POLL).await;
            }
            tokio::time::sleep(POLL * 5).await;
        }
        Ok(())
    }

    /// Claude puts the message into its input box. The app has its own.
    async fn take_out_of_box(&self, id: &str, running: &Running, text: &str) -> Result<(), String> {
        let is_there = || {
            self.hub
                .input_box(id)
                .is_some_and(|shown| !shown.is_empty())
        };
        let deadline = Instant::now() + BOX_WAIT;
        while !is_there() && Instant::now() < deadline {
            tokio::time::sleep(POLL).await;
        }
        let rows = text.lines().map(|line| 1 + line.len() / 40).sum();
        if is_there() {
            self.empty_box(id, running, rows).await?;
        }
        Ok(())
    }
}

/// Whether `below` is the message right after the wanted one. Commands that
/// Claude runs itself stand in its list too, but the app has no message of
/// them.
fn is_next(below: Option<&str>, newer: &[Point]) -> bool {
    let (Some(below), Some(next)) = (below, newer.last()) else {
        return false;
    };
    below.starts_with('/') || is_row_of(below, &next.text)
}

#[cfg(test)]
#[path = "rewind_tests.rs"]
mod tests;
