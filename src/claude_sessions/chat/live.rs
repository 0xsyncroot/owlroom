//! The text Claude is writing. It arrives in whole lines, and a moment after
//! it is finished the transcript has it, too.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::state::View;
use super::text::{MAX_ID, cap};
use super::{Body, ChatEntry, Current, LiveText};

const MAX_LIVE: usize = 256 * 1024;
/// How long finished text may wait for the transcript.
const LAST_WAIT: Duration = Duration::from_secs(2);

/// All of the text goes out each time to everybody with an older version: this
/// much of it in a millisecond, for each of them.
const BYTES_PER_MS: usize = 512;

/// Whether `current` only has more of a long text, soon after the last one.
pub(super) fn may_wait(view: &View, current: &Current) -> bool {
    let (Some(sent), Some(live)) = (&view.sent, &current.live) else {
        return false;
    };
    let pause = Duration::from_millis((live.text.len() / BYTES_PER_MS) as u64);
    view.sent_at.elapsed() < pause
        && sent.live.is_some()
        && *sent
            == Current {
                live: sent.live.clone(),
                ..current.clone()
            }
}

impl LiveText {
    /// What this has more than `sent`, for those who have that. `None` when it
    /// is another text, or lost its beginning to the transcript.
    pub(super) fn added_to(&self, sent: &Self) -> Option<Self> {
        let added = self.text.strip_prefix(&sent.text)?;
        (self.message_id == sent.message_id).then(|| Self {
            message_id: self.message_id.clone(),
            text: added.to_string(),
            after: Some(sent.text.encode_utf16().count()),
        })
    }
}

#[derive(Default)]
pub(super) struct Live {
    message_id: String,
    text: String,
    /// In the transcript already, but the hook has not said it yet.
    early: Vec<String>,
    /// When this message last said something, and when the one before it did.
    /// The transcript stamps a text when it is finished. The hook may be many
    /// seconds behind: it waits for the command after the text, too.
    said_ms: i64,
    after_ms: i64,
    /// The turn is over; the text goes away then.
    until: Option<Instant>,
    turn: Turn,
}

/// For how long Claude takes to say something.
#[derive(Default, Clone, Copy)]
struct Turn {
    is_on: bool,
    /// Since then nothing was said. `None` also when the prompt came while
    /// Claude was at work: what it says next may be about the one before.
    asked: Option<Instant>,
}

/// Texts that may be ahead of the hook.
const MAX_EARLY: usize = 4;

impl Live {
    /// Of a process that began then.
    pub(super) fn since(since_ms: i64) -> Self {
        Self {
            said_ms: since_ms,
            after_ms: since_ms,
            ..Self::default()
        }
    }

    /// Returns how long it took when these are the first words of a turn.
    pub(super) fn add(&mut self, note: &Value, now_ms: i64) -> Option<Duration> {
        let text = |key: &str| note[key].as_str().unwrap_or_default();
        let message_id = cap(text("message_id"), MAX_ID).0;
        if message_id != self.message_id {
            self.message_id = message_id;
            self.text.clear();
            self.after_ms = self.said_ms;
        }
        self.said_ms = now_ms;
        self.until = None;
        if self.text.len() < MAX_LIVE {
            self.text.push_str(text("delta"));
        }
        let early = std::mem::take(&mut self.early);
        self.early = early.into_iter().filter_map(|w| self.match_up(w)).collect();
        self.turn.asked.take().map(|asked| asked.elapsed())
    }

    /// These are in the transcript now. Each may come only once.
    pub(super) fn written(&mut self, entries: &[ChatEntry]) {
        for entry in entries {
            if let Body::Text { text } = &entry.body
                // The clock is the same, but not every line is stamped alike.
                && entry.at_ms >= self.after_ms - 1000
                && let Some(early) = self.match_up(text.trim().to_string())
            {
                self.early.push(early);
                let old = self.early.len().saturating_sub(MAX_EARLY);
                self.early.drain(..old);
            }
        }
    }

    /// Take what both have from the start of the text. Returns what of
    /// `written` is still to come.
    fn match_up(&mut self, written: String) -> Option<String> {
        let text = self.text.trim_start();
        if text.is_empty() {
            Some(written)
        } else if let Some(rest) = text.strip_prefix(&written) {
            self.text = rest.trim_start().to_string();
            None
        // It comes in whole lines, so this is no coincidence.
        } else if let Some(rest) = written.strip_prefix(text) {
            let rest = rest.trim_start().to_string();
            self.text.clear();
            Some(rest)
        } else {
            Some(written)
        }
    }

    /// What is still missing of the last turn will not come any more. A
    /// prompt may also wait while Claude goes on, so the text stays.
    pub(super) fn next_turn(&mut self) {
        self.early.clear();
        self.turn.asked = (!self.turn.is_on).then(Instant::now);
        self.turn.is_on = true;
    }

    pub(super) fn turn_over(&mut self) {
        self.turn = Turn::default();
        if !self.text.is_empty() {
            self.until.get_or_insert(Instant::now() + LAST_WAIT);
        }
    }

    pub(super) fn clear(&mut self) {
        *self = Self {
            turn: self.turn,
            ..Self::since(self.said_ms)
        };
    }

    pub(super) fn shown(&mut self) -> Option<LiveText> {
        if self.until.is_some_and(|until| Instant::now() >= until) {
            self.clear();
        }
        (!self.text.trim().is_empty()).then(|| LiveText {
            message_id: self.message_id.clone(),
            text: cap(&self.text, MAX_LIVE).0,
            after: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(live: &mut Live, id: &str, delta: &str) -> Option<String> {
        live.add(&json!({ "message_id": id, "delta": delta }), 5000);
        live.shown().map(|live| live.text)
    }

    #[test]
    fn only_the_first_words_after_a_prompt_are_timed() {
        let mut live = Live::since(0);
        let says = |live: &mut Live| live.add(&json!({ "message_id": "a", "delta": "x" }), 1);
        assert_eq!(says(&mut live), None, "nobody asked");
        live.turn_over();
        live.next_turn();
        // What the last turn left goes away meanwhile.
        live.until = Some(Instant::now());
        assert!(live.shown().is_none());
        assert!(says(&mut live).is_some());
        assert_eq!(says(&mut live), None);
        // Asked while Claude is at work.
        live.next_turn();
        assert_eq!(says(&mut live), None);
        // A turn without a word, and then something nobody asked for.
        live.turn_over();
        live.next_turn();
        live.turn_over();
        assert_eq!(says(&mut live), None);
    }

    fn entry(text: &str, at_ms: i64) -> ChatEntry {
        let text = text.to_string();
        ChatEntry {
            id: "e".into(),
            at_ms,
            prompt_id: None,
            body: Body::Text { text },
        }
    }

    #[test]
    fn a_long_text_goes_out_less_often() {
        let current = |bytes: usize| Current {
            live: Some(LiveText {
                message_id: "m".into(),
                text: "x".repeat(bytes),
                after: None,
            }),
            ..Current::default()
        };
        let mut view = View {
            follower: None,
            epoch: 1,
            seq: 1,
            sent: Some(current(200_000)),
            sent_at: Instant::now(),
            unnamed: Vec::new(),
            looked_up: Instant::now(),
        };
        assert!(may_wait(&view, &current(200_100)));
        // Whatever else is new goes out at once, and the end of the text.
        let mut other = current(200_100);
        other.started = true;
        assert!(!may_wait(&view, &other));
        assert!(!may_wait(&view, &Current::default()));
        view.sent_at -= Duration::from_millis(400);
        assert!(!may_wait(&view, &current(200_100)));
        view.sent = Some(current(400));
        view.sent_at = Instant::now();
        assert!(!may_wait(&view, &current(500)), "short ones never wait");
    }

    #[test]
    fn only_what_was_added_to_the_same_text() {
        let of = |message_id: &str, text: &str| LiveText {
            message_id: message_id.into(),
            text: text.into(),
            after: None,
        };
        let sent = of("m1", "Chào 👋\n");
        let added = of("m1", "Chào 👋\nMai").added_to(&sent).unwrap();
        // The hand counts twice in JavaScript.
        assert_eq!((added.text.as_str(), added.after), ("Mai", Some(8)));
        let nothing = sent.added_to(&sent).unwrap();
        assert_eq!((nothing.text.as_str(), nothing.after), ("", Some(8)));
        assert_eq!(of("m2", "Chào 👋\nMai").added_to(&sent), None);
        assert_eq!(of("m1", "Mai").added_to(&sent), None);
    }

    #[test]
    fn text_grows_until_the_transcript_has_it() {
        let mut live = Live::since(4000);
        assert_eq!(said(&mut live, "m1", "One.\n").as_deref(), Some("One.\n"));
        assert_eq!(
            said(&mut live, "m1", "\nTwo.").as_deref(),
            Some("One.\n\nTwo.")
        );
        // Something older that sounds the same.
        live.written(&[entry("One.", 100)]);
        assert!(live.shown().unwrap().text.starts_with("One."));
        live.written(&[entry("One.\n\nTwo.", 5100)]);
        assert_eq!(live.shown(), None);
        assert_eq!(said(&mut live, "m2", "Next\n").as_deref(), Some("Next\n"));
    }

    /// As with `Before.` and `Second block.` in one message of Claude's.
    #[test]
    fn a_message_of_several_parts_goes_away_part_by_part() {
        let mut live = Live::default();
        said(&mut live, "m1", "Before.\nSecond\n");
        live.written(&[entry("Before.", 5100)]);
        assert_eq!(live.shown().unwrap().text, "Second\n");
        // The transcript was faster than the hook.
        live.written(&[entry("Second\n\nblock.", 5100)]);
        assert_eq!(live.shown(), None);
        assert_eq!(said(&mut live, "m1", "block.\n"), None);
        assert_eq!(
            said(&mut live, "m1", "Third").as_deref().map(str::trim),
            Some("Third")
        );
    }

    /// As with a text before a long command, which the hook waits for.
    #[test]
    fn text_goes_away_however_late_the_hook_was() {
        let mut live = Live::since(1000);
        let say = |live: &mut Live, id: &str, now_ms| {
            live.add(&json!({ "message_id": id, "delta": "I look." }), now_ms);
            live.shown().map(|live| live.text)
        };
        assert_eq!(say(&mut live, "m1", 60_000).as_deref(), Some("I look."));
        live.written(&[entry("I look.", 5000)]);
        assert_eq!(live.shown(), None);
        // The next one sounds the same. Somebody opens the chat, so the first
        // one comes once more.
        say(&mut live, "m2", 90_000);
        live.written(&[entry("I look.", 5000)]);
        assert!(live.shown().is_some(), "that was another one");
        live.written(&[entry("I look.", 62_000)]);
        assert_eq!(live.shown(), None);
    }

    /// Most answers are one line, and it is finished at once.
    #[test]
    fn an_answer_that_the_transcript_had_first_is_not_shown_twice() {
        let mut live = Live::default();
        live.written(&[entry("Done.", 5100)]);
        assert_eq!(said(&mut live, "m1", "Done."), None);
        assert_eq!(said(&mut live, "m2", "But").as_deref(), Some("But"));
        live.clear();
        live.written(&[entry("Before.", 5100)]);
        assert_eq!(said(&mut live, "m3", "B\n").as_deref(), Some("B\n"));
    }

    /// Claude goes on writing.
    #[test]
    fn a_prompt_in_the_middle_of_a_turn_leaves_the_text() {
        let mut live = Live::default();
        said(&mut live, "m1", "One.\n");
        live.next_turn();
        assert!(live.until.is_none(), "the turn is not over");
        assert_eq!(live.shown().unwrap().text, "One.\n");
        said(&mut live, "m1", "Two.");
        live.written(&[entry("One.\nTwo.", 5100)]);
        assert_eq!(live.shown(), None);
    }

    #[test]
    fn a_turn_that_ends_leaves_nothing_behind() {
        let mut live = Live::default();
        said(&mut live, "m1", "half");
        live.turn_over();
        assert!(live.shown().is_some(), "the transcript may still come");
        live.until = Some(Instant::now());
        assert_eq!(live.shown(), None);
        said(&mut live, "m2", "x");
        live.clear();
        assert_eq!(live.shown(), None);
    }
}
