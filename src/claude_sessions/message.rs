//! A message as it is pasted into Claude, and what it looks like there.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::attachments::{Prompt, is_picture};
use super::is_invisible_format;
use super::screen::dense;
use crate::text_fold::visible;

/// A part of a message that is this short proves nothing.
const MIN_PART: usize = 4;
/// Longer texts are folded up by Claude.
const MAX_COMPARED: usize = 2_000;
const PASTE_MARK: &str = "[Pastedtext#";

/// How much of a message the box shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fit {
    All,
    /// All that one can see is right, and Claude's marks for pastes may stand
    /// for the rest. More of it may be on its way.
    Seems,
    /// The rest is still missing.
    Begun,
    No,
}

pub(super) struct Message {
    /// What is pasted: nothing that could end the paste early.
    pub(super) text: String,
    /// The characters one sees.
    seen: String,
    /// The paths of pictures, each pasted alone before the text.
    pub(super) pictures: Vec<String>,
}

impl Message {
    pub(super) fn new(text: &str) -> Self {
        let text = pasteable(text);
        Self {
            seen: visible(&dense(&text)),
            text,
            pictures: Vec::new(),
        }
    }

    pub(super) fn with_pictures(prompt: &Prompt) -> Self {
        let path = |path: &std::path::PathBuf| pasteable(&path.to_string_lossy());
        Self {
            pictures: prompt.pictures.iter().map(path).collect(),
            ..Self::new(&prompt.text)
        }
    }

    /// Nothing that anybody could see, such as control characters only.
    pub(super) fn is_blank(&self) -> bool {
        self.pictures.is_empty() && self.text.chars().all(is_invisible)
    }

    /// The first `count` pictures and nothing else.
    pub(super) fn shows_pictures(&self, shown: &str, count: usize) -> bool {
        without_marks(&visible(shown), count) == ("", count)
    }

    /// Only the beginning of what we paste, as it is on the way.
    pub(super) fn is_begun_as(&self, shown: &str) -> bool {
        let shown = visible(shown);
        let (rest, count) = without_marks(&shown, self.pictures.len());
        let is_path = |path: &String| visible(&dense(path)).contains(rest);
        count > 0 && (rest.is_empty() || self.seen.contains(rest))
            || self.pictures.iter().any(is_path)
    }

    /// Whether `shown`, without whitespace, is this message and no more:
    /// itself, or Claude's mark for it. `cut` when the screen only has room
    /// for a part.
    pub(super) fn is_shown_as(&self, shown: &str, cut: bool) -> bool {
        let shown = visible(shown);
        let (shown, count) = without_marks(&shown, self.pictures.len());
        if count < self.pictures.len() && !cut {
            return false;
        }
        shown == self.seen
            || is_one_mark(shown, PASTE_MARK)
            || self.may_be_a_picture() && is_one_mark(shown, "[Image#")
            || cut && shown.chars().count() >= MIN_PART && self.seen.contains(shown)
            || self.is_nearly(shown)
    }

    /// The console of Windows hands on a long text in pieces. Claude folds up
    /// each big one and shows the others, so the box has both. `cut` when it
    /// may begin with any part.
    pub(super) fn fit(&self, shown: &str, cut: bool) -> Fit {
        if self.is_shown_as(shown, false) {
            return Fit::All;
        }
        let shown = visible(shown);
        let (mut rest, count) = without_marks(&shown, self.pictures.len());
        if rest.is_empty() || count < self.pictures.len() && !cut {
            return Fit::No;
        }
        let (seen, mut at, mut may_skip) = (sure(&self.seen), 0, cut);
        while !rest.is_empty() {
            if let Some(after) = after_paste_mark(rest) {
                (rest, may_skip) = (after, true);
                continue;
            }
            let part = &rest[..rest.find(PASTE_MARK).unwrap_or(rest.len())];
            rest = &rest[part.len()..];
            let part = sure(part);
            let found = match may_skip {
                // A part this short is everywhere.
                true if part.chars().count() < MIN_PART => {
                    seen.ends_with(&part).then(|| seen.len() - part.len())
                }
                true if rest.is_empty() && seen[at..].ends_with(&part) => {
                    Some(seen.len() - part.len())
                }
                true => seen[at..].find(&part).map(|skipped| at + skipped),
                false => seen[at..].starts_with(&part).then_some(at),
            };
            let Some(start) = found else {
                return Fit::No;
            };
            (at, may_skip) = (start + part.len(), false);
        }
        let is_end = !may_skip && at == seen.len();
        match cut && !shown.contains(PASTE_MARK) {
            true if is_end => Fit::All,
            _ if !may_skip && !is_end => Fit::Begun,
            _ => Fit::Seems,
        }
    }

    /// Claude reads the path of a picture and shows a number instead.
    fn may_be_a_picture(&self) -> bool {
        let path = self.seen.trim_matches(['"', '\'']).to_lowercase();
        is_picture(&path)
    }

    /// Nobody agrees how many cells some characters take, so they and what
    /// stands next to them may be missing on our screen.
    fn is_nearly(&self, shown: &str) -> bool {
        if !self.seen.chars().any(has_no_sure_width) {
            return false;
        }
        let (all, shown): (Vec<_>, Vec<_>) = (self.seen.chars().collect(), shown.chars().collect());
        if all.len() > MAX_COMPARED || shown.is_empty() || shown.len() > all.len() {
            return false;
        }
        in_common(&all, &shown) * 10 >= shown.len() * 9 && shown.len() * 2 >= all.len()
    }
}

/// Whether `shown` is nothing but some of `messages`, each as often as it
/// likes, and Claude's marks for pastes and pictures.
pub(super) fn are_all_of(messages: &[Arc<Message>], shown: &str) -> bool {
    let shown = visible(shown);
    let is_text = |message: &&Arc<Message>| !message.seen.is_empty();
    // Where the next part may begin. One text may begin like another.
    let mut places = BTreeSet::from([0]);
    while let Some(at) = places.pop_first() {
        let rest = &shown[at..];
        if rest.is_empty() {
            return !messages.is_empty();
        }
        let texts = messages.iter().filter(is_text);
        places.extend(
            texts
                .filter(|message| rest.starts_with(&message.seen))
                .map(|message| at + message.seen.len()),
        );
        let is_mark = [PASTE_MARK, "[Image#"]
            .iter()
            .any(|start| rest.starts_with(start));
        places.extend(rest.find(']').filter(|_| is_mark).map(|end| at + end + 1));
    }
    false
}

/// `shown` behind up to `most` numbered pictures, and how many these were.
fn without_marks(shown: &str, most: usize) -> (&str, usize) {
    let mut rest = shown;
    for count in 0..most {
        let after = rest.strip_prefix("[Image#").and_then(|r| r.split_once(']'));
        match after {
            Some((number, after)) if number.bytes().all(|b| b.is_ascii_digit()) => rest = after,
            _ => return (rest, count),
        }
    }
    (rest, most)
}

/// What stands behind `[Pasted text #3 +12 lines]`.
fn after_paste_mark(text: &str) -> Option<&str> {
    let (mark, after) = text.strip_prefix(PASTE_MARK)?.split_once(']')?;
    let (number, lines) = mark.split_once('+').unwrap_or((mark, "0lines"));
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let lines = lines.trim_end_matches('s').strip_suffix("line")?;
    (is_number(number) && is_number(lines)).then_some(after)
}

/// Without the characters that our screen may have lost.
fn sure(text: &str) -> String {
    text.chars().filter(|c| !has_no_sure_width(*c)).collect()
}

/// `[Pasted text #3 +12 lines]`, and nothing before or after it.
fn is_one_mark(shown: &str, start: &str) -> bool {
    let rest = shown.strip_prefix(start);
    rest.is_some_and(|rest| rest.find(']') == Some(rest.len() - 1))
}

fn has_no_sure_width(c: char) -> bool {
    !matches!(c as u32,
        0..=0x52f | 0x1e00..=0x1fff | 0x2010..=0x2027 | 0x3000..=0x9fff | 0xf900..=0xfaff
        | 0x1100..=0x11ff | 0xff00..=0xffef)
}

/// How many characters both have in the same order.
fn in_common(a: &[char], b: &[char]) -> usize {
    let mut row = vec![0; b.len() + 1];
    for x in a {
        let mut before = 0;
        for (at, y) in b.iter().enumerate() {
            let above = row[at + 1];
            row[at + 1] = if x == y {
                before + 1
            } else {
                above.max(row[at])
            };
            before = above;
        }
    }
    row[b.len()]
}

/// `text` without anything that could end the paste early.
fn is_invisible(c: char) -> bool {
    c.is_whitespace() || is_invisible_format(c)
}

fn pasteable(text: &str) -> String {
    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
    while text.contains("\x1b[201~") {
        text = text.replace("\x1b[201~", "");
    }
    text.retain(|c| !c.is_control() || c == '\n' || c == '\t');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shows(message: &str, shown: &str) -> bool {
        Message::new(message).is_shown_as(&dense(shown), false)
    }

    #[test]
    fn what_nobody_can_see_is_no_message() {
        for text in [
            "",
            " \n\t",
            "\u{0}\u{7}\x1b",
            "\x1b[201~",
            "\u{200b}\u{2060}",
        ] {
            assert!(Message::new(text).is_blank(), "{text:?}");
        }
        for text in ["a", " ?\n", "👍", "\x07x"] {
            assert!(!Message::new(text).is_blank(), "{text:?}");
        }
    }

    #[test]
    fn a_prompt_can_not_end_its_own_paste() {
        let sneaky = "a\x1b[2\x1b[201~01~\rb\u{9b}201~\x03";
        let clean = pasteable(sneaky);
        assert_eq!(clean, "a\nb201~");
        assert_eq!(pasteable("a\r\nb\tc"), "a\nb\tc");
    }

    #[test]
    fn a_long_text_may_come_in_pieces() {
        let text = "You lead all sessions:\n1. One table for all → today\n2. Lock parts\n3. Print";
        let fit = |shown: &str, cut| Message::new(text).fit(&dense(shown), cut);
        // As 2.1.354 drew them.
        let mark = "[Pasted text #1 +1 lines]";
        assert_eq!(fit(&format!("{mark}lock parts"), false), Fit::No);
        assert_eq!(fit(mark, false), Fit::All);
        assert_eq!(
            fit(
                &format!("{mark} table for all → today 2. Lock parts 3. Print"),
                false
            ),
            Fit::Seems
        );
        assert_eq!(fit(&format!("{mark} for all to"), false), Fit::Begun);
        assert_eq!(
            fit(&format!("{mark}[Pasted text #2 +2 lines]"), false),
            Fit::Seems
        );
        assert_eq!(
            fit(&format!("{mark}2. Lock[Pasted text #3] 3. Print"), false),
            Fit::Seems
        );
        assert_eq!(fit(&format!("You lead{mark}int"), false), Fit::Seems);
        assert_eq!(fit("You lead all", false), Fit::Begun);
        assert_eq!(fit("2. Lock parts 3. Print", true), Fit::All);
        assert_eq!(fit("2. Lock parts", true), Fit::Begun);
        assert_eq!(fit("2. Lock parts 3. Print", false), Fit::No);
        // The words of a person, before, between and behind.
        for theirs in [
            format!("wait {mark} 3. Print"),
            format!("{mark} no! 3. Print"),
            format!("{mark} 3. Print please"),
            format!("{mark}ok"),
            "wait".into(),
            String::new(),
        ] {
            assert_eq!(fit(&theirs, false), Fit::No, "{theirs}");
        }
    }

    #[test]
    fn letters_are_the_same_however_they_are_written() {
        assert!(shows("Vie\u{323}\u{302}t Nam", "Vi\u{1ec7}t Nam"));
        assert!(shows("fix\tit\n now", "fix    it now"));
    }

    /// What 2.1.354 drew, as our screen has it.
    #[test]
    fn characters_of_unsure_width_may_hide_others() {
        let family = "hi 👨\u{200d}👩\u{200d}👧 family ⚠\u{fe0f} warn 👍🏽 ok";
        assert!(shows(family, "hi 👨 family ⚠ warn 👍 ok"));
        assert!(shows("नमस्ते ok", "नमस्तok"));
        assert!(!shows("done 👍", "old words done 👍"));
        assert!(!shows("done ok", "done o"));
    }

    #[test]
    fn a_picture_has_a_number() {
        assert!(shows("C:\\a b\\shot one.PNG", "[Image #1]"));
        assert!(shows("'/tmp/a.jpg'", "[Image #12]"));
        assert!(!shows("/tmp/a.txt", "[Image #1]"));
        assert!(!shows("/tmp/a.jpg", "[Image #1] and"));
    }

    #[test]
    fn pictures_stand_before_the_text() {
        let message = Message::with_pictures(&Prompt {
            text: "look here".into(),
            pictures: vec!["/a b/x.png".into(), "/a b/y.png".into()],
        });
        let shows = |shown: &str, cut| message.is_shown_as(&dense(shown), cut);
        assert!(shows("[Image #1] [Image #2] look here", false));
        assert!(!shows("[Image #2] look here", false));
        assert!(!shows("look here", false));
        assert!(!shows("[Image #1] [Image #2] [Image #3] look here", false));
        assert!(!shows("[Image #1] [Image #2]", false));
        assert!(shows("look here", true));
        assert!(message.shows_pictures(&dense("[Image #7]"), 1));
        assert!(!message.shows_pictures(&dense("[Image #7]"), 2));
        assert!(!message.shows_pictures(&dense("[Image #7] a"), 1));
        for ours in [
            "[Image #1]",
            "/a b/x.png",
            "[Image #1]/a b/y.png",
            "[Image #1] [Image #2] look",
        ] {
            assert!(message.is_begun_as(&dense(ours)), "{ours}");
        }
        assert!(!message.is_begun_as(&dense("a draft")));
        assert!(!message.is_begun_as(&dense("[Image #1] a draft")));
        assert!(!message.is_blank());
    }
}
