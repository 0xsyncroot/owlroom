//! Claude's input box, read from the screen.

use std::ops::Range;
use std::sync::Arc;

use super::grid::Screen;
use super::message::{Fit, Message, are_all_of};
use super::screen::dense;

/// A line of the box is at least this long, however narrow the terminal is.
const MIN_LINE: usize = 5;

/// What the box holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct InputBox {
    /// Without whitespace. A shell command keeps its `!`.
    text: String,
    /// Claude shows a faint text behind it. The cursor covers the first
    /// character of that one, so here it counts as text.
    hint: bool,
    /// The terminal is too small for all of it.
    cut: bool,
}

impl InputBox {
    /// `None` when it isn't on the screen, such as while Claude shows a list
    /// to choose from.
    ///
    /// It is a `❯` right below a line, and ends at the next one. A `!` stands
    /// there instead for a shell command. The line says so when there is more
    /// text above.
    pub(super) fn read(screen: &Screen) -> Option<Self> {
        let rows = &screen.rows;
        let place = place(rows)?;
        let text_of = |rows: &[String]| {
            let text = dense(&rows[place.clone()].concat());
            text.strip_prefix('❯').map(str::to_string).unwrap_or(text)
        };
        let text = text_of(&screen.bright);
        Some(Self {
            hint: text_of(rows).len() > text.len(),
            cut: says_more(&rows[place.start - 1], '↑')
                || rows.get(place.end).is_none_or(|row| says_more(row, '↓')),
            text,
        })
    }

    /// When it is higher than the screen: all that stands above its last line.
    /// It could also be something else, so compare it with what was pasted.
    pub(super) fn higher_than(rows: &[String]) -> Option<Self> {
        let end = rows.iter().rposition(|row| is_line(row))?;
        let text = dense(&rows[..end].concat());
        (end * 2 > rows.len() && !rows[..end].iter().any(|row| is_line(row))).then_some(Self {
            text: text.strip_prefix('❯').map(str::to_string).unwrap_or(text),
            hint: false,
            cut: true,
        })
    }

    /// The rows below it.
    pub(super) fn footer(rows: &[String]) -> Option<&[String]> {
        place(rows).map(|place| &rows[place.end..])
    }

    pub(super) fn is_in(rows: &[String]) -> bool {
        place(rows).is_some()
    }

    /// Nothing that Enter would send.
    pub(super) fn is_empty(&self) -> bool {
        self.text.is_empty() || self.hint && self.text.chars().count() == 1
    }

    /// This message and nothing else.
    pub(super) fn holds(&self, message: &Message) -> bool {
        let without_hint = || {
            let mut text = self.text.clone();
            text.pop();
            text
        };
        message.is_shown_as(&self.text, self.cut)
            || self.hint && message.is_shown_as(&without_hint(), self.cut)
    }

    pub(super) fn fit(&self, message: &Message) -> Fit {
        if self.is_empty() {
            return Fit::No;
        }
        match self.holds(message) && !self.cut {
            true => Fit::All,
            false => message.fit(&self.text, self.cut),
        }
    }

    /// The message, or a piece of it.
    pub(super) fn is_from(&self, message: &Message) -> bool {
        !self.is_empty()
            && (self.holds(message)
                || self.fit(message) != Fit::No
                || message.is_shown_as(&self.text, true)
                || message.is_begun_as(&self.text))
    }

    /// Nothing but some of these messages, and pastes that Claude folded up.
    pub(super) fn is_made_of(&self, messages: &[Arc<Message>]) -> bool {
        !self.is_empty() && !self.cut && are_all_of(messages, &self.text)
    }

    /// Only the first `count` pictures of the message.
    pub(super) fn holds_pictures(&self, message: &Message, count: usize) -> bool {
        match count {
            0 => self.is_empty(),
            _ => message.shows_pictures(&self.text, count),
        }
    }

    /// Text that Claude can put aside, and back once a message went out. It
    /// doesn't put back a shell command, and has room for one text only.
    pub(super) fn can_go_aside(&self, rows: &[String]) -> bool {
        let news = place(rows).map(|place| &rows[place.start.saturating_sub(3)..place.start]);
        let is_taken = |row: &String| row.to_lowercase().contains("stashed");
        !self.is_empty()
            && !self.text.starts_with('!')
            && news.is_some_and(|rows| !rows.iter().any(is_taken))
    }
}

/// The rows of the box, without its lines.
fn place(rows: &[String]) -> Option<Range<usize>> {
    let first = (1..rows.len()).rev().find(|row| {
        let above = &rows[row - 1];
        is_line(above) && rows[*row].starts_with(['❯', '!']) || says_more(above, '↑')
    })?;
    let is_end = |row: &String| is_line(row) || says_more(row, '↓');
    match rows[first..].iter().position(is_end) {
        Some(len) => Some(first..first + len),
        None => says_more(&rows[first - 1], '↑').then_some(first..rows.len()),
    }
}

/// It may carry the name of the session at its end.
fn is_line(row: &str) -> bool {
    row.chars().take(MIN_LINE).filter(|c| *c == '─').count() == MIN_LINE
}

/// `─── ↑ 3 more ───`
fn says_more(row: &str, arrow: char) -> bool {
    let rest = row.trim_start_matches('─');
    let number = rest.trim_start().strip_prefix(arrow).map(str::trim_start);
    let more = number.map(|text| text.trim_start_matches(|c: char| c.is_ascii_digit()));
    rest.len() < row.len() && more.is_some_and(|text| text.trim_start().starts_with("more"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(screen: &str) -> Option<InputBox> {
        let rows: Vec<_> = screen.lines().map(str::to_string).collect();
        InputBox::read(&Screen {
            bright: rows.clone(),
            rows,
        })
    }

    fn text(screen: &str) -> Option<String> {
        read(screen).map(|input_box| input_box.text)
    }

    /// As 2.1.354 draws them.
    #[test]
    fn the_box_is_found_between_its_lines() {
        let screen = |inside: &str| {
            format!(
                "❯ hello\n\n● Hi.\n              ◐ medium · /effort\n────── login ──\n{inside}\n───────────────\n  ⏵⏵ bypass permissions on"
            )
        };
        assert_eq!(text(&screen("❯")).as_deref(), Some(""));
        assert_eq!(
            text(&screen("❯\u{a0}note 1\n  and more")).as_deref(),
            Some("note1andmore")
        );
        assert_eq!(text(&screen("! ls -l")).as_deref(), Some("!ls-l"));
        let trust = "──────────\n Trust this folder?\n\n ❯ No, exit\n   Yes, I trust this folder\n\n enter to confirm · esc to cancel";
        assert_eq!(text(trust), None);
        let old_prompt = "──────────\n❯ hello\n\n● Hi.";
        assert_eq!(text(old_prompt), None);
        // The list that `/resume` opens.
        let resume = "❯ /resume\n\n▔▔▔▔▔▔▔▔▔▔\n  Resume session\n\n  ⌕ apples\n\n  ❯ first apples\n    25 seconds ago";
        assert_eq!(text(resume), None);
    }

    #[test]
    fn a_small_terminal_shows_a_part() {
        let screen =
            "    ctrl+y to paste\n─── ↑ 14 more ─────\n  w1 w2\n  w3\n───────────────\n  ⏵⏵ bypass";
        let shown = read(screen).unwrap();
        assert_eq!((shown.text.as_str(), shown.cut), ("w1w2w3", true));
        assert!(shown.holds(&Message::new("w0 w1 w2 w3")));
        assert!(!shown.holds(&Message::new("w1 w2")));
        // Nothing below it fits.
        let shown = read("─── ↑ 14 more ─────\n  w1 w2").unwrap();
        assert!(shown.holds(&Message::new("w0 w1 w2 w3")));
        let shown = read("─────────\n❯ w0 w1\n─── ↓ 14 more ─────").unwrap();
        assert!(shown.holds(&Message::new("w0 w1 w2 w3")));
    }

    /// The cursor stands on the first character, the others are faint.
    #[test]
    fn a_hint_is_not_a_draft() {
        let shown = |all: &str, bright: &str| {
            let rows = |inside: &str| ["──────", inside, "──────"].map(str::to_string).to_vec();
            let (rows, bright) = (rows(all), rows(bright));
            InputBox::read(&Screen { rows, bright }).unwrap()
        };
        assert!(shown("❯ Press up to edit queued messages", "❯ P").is_empty());
        assert!(shown("❯", "❯").is_empty());
        assert!(!shown("❯ P", "❯ P").is_empty());
        let started = shown("❯ /add-dir /path", "❯ /ad");
        assert!(!started.is_empty());
        assert!(started.holds(&Message::new("/a")));
        assert!(!started.holds(&Message::new("/")));
    }

    #[test]
    fn only_the_message_itself_counts() {
        let holds = |inside: &str, message: &str| {
            let screen = format!("──────\n❯ {inside}\n──────");
            read(&screen).unwrap().holds(&Message::new(message))
        };
        assert!(holds("fix it", "fix it"));
        assert!(!holds("old words fix it", "fix it"));
        assert!(!holds("fix itfix it", "fix it"));
        assert!(!holds("fix", "fix it"));
        assert!(holds("[Pasted text #3 +12 lines]", "a\nb"));
        assert!(!holds("old [Pasted text #3 +12 lines]", "a\nb"));
        assert!(!holds("[Pasted text #1][Pasted text #2]", "a\nb"));
    }

    /// As 2.1.358 draws them.
    #[test]
    fn a_draft_goes_aside_when_it_comes_back() {
        let can = |news: &str, inside: &str| {
            let screen = format!("● Hi.\n\n   {news}\n────────\n{inside}\n────────\n  ⏵⏵ bypass");
            let rows: Vec<_> = screen.lines().map(str::to_string).collect();
            read(&screen).unwrap().can_go_aside(&rows)
        };
        assert!(can("◐ medium · /effort", "❯ half a draft"));
        assert!(can("draft restored", "❯ [Image #1] with words"));
        assert!(!can("◐ medium · /effort", "❯"));
        assert!(!can("◐ medium · /effort", "! ls -l"));
        assert!(!can("◐ medium · /effort · draft stashed", "❯ another"));
        assert!(!can("› Stashed (auto-restores after submit)", "❯ another"));
    }

    #[test]
    fn several_messages_may_stand_in_a_row() {
        let of = |inside: &str, messages: &[&str]| {
            let screen = format!("──────\n❯ {inside}\n──────");
            let messages = messages.iter().map(|text| Arc::new(Message::new(text)));
            read(&screen)
                .unwrap()
                .is_made_of(&messages.collect::<Vec<_>>())
        };
        // What 2.1.354 showed after it had stood still.
        assert!(of("say one end[Pasted text #1 +1 line]", &["say one end"]));
        assert!(of(
            "say one endsay two end",
            &["say two end", "say one end"]
        ));
        assert!(of("[Pasted text #1 +1 line] ab", &["a", "ab"]));
        assert!(!of("old words say one end", &["say one end"]));
        assert!(!of("say one end and more", &["say one end"]));
        assert!(!of("say one", &["say one end"]));
        assert!(!of("[Pasted text #1 +1 line]", &[]));
        assert!(!of("", &["say one end"]));
    }
}
