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

/// All of the text goes out each time, to everybody who reads along: this much
/// of it in a millisecond, for each of them.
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

#[derive(Default)]
pub(super) struct Live {
    message_id: String,
    text: String,
    /// In the transcript already, but the hook has not said it yet.
    early: Vec<String>,
    began_ms: i64,
    /// The turn is over; the text goes away then.
    until: Option<Instant>,
}

/// Texts that may be ahead of the hook.
const MAX_EARLY: usize = 4;

impl Live {
    pub(super) fn add(&mut self, note: &Value, now_ms: i64) {
        let text = |key: &str| note[key].as_str().unwrap_or_default();
        let message_id = cap(text("message_id"), MAX_ID).0;
        if message_id != self.message_id {
            self.message_id = message_id;
            self.text.clear();
            self.began_ms = now_ms;
        }
        self.until = None;
        if self.text.len() < MAX_LIVE {
            self.text.push_str(text("delta"));
        }
        let early = std::mem::take(&mut self.early);
        self.early = early.into_iter().filter_map(|w| self.match_up(w)).collect();
    }

    /// These are in the transcript now. Each may come only once.
    pub(super) fn written(&mut self, entries: &[ChatEntry]) {
        for entry in entries {
            if let Body::Text { text } = &entry.body
                // The clock is the same, but not every line is stamped alike.
                && entry.at_ms >= self.began_ms - 1000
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
    }

    pub(super) fn turn_over(&mut self) {
        if !self.text.is_empty() {
            self.until.get_or_insert(Instant::now() + LAST_WAIT);
        }
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn shown(&mut self) -> Option<LiveText> {
        if self.until.is_some_and(|until| Instant::now() >= until) {
            self.clear();
        }
        (!self.text.trim().is_empty()).then(|| LiveText {
            message_id: self.message_id.clone(),
            text: cap(&self.text, MAX_LIVE).0,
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
    fn text_grows_until_the_transcript_has_it() {
        let mut live = Live::default();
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
