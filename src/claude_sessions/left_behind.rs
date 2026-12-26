//! Messages of the app that Claude did not take in time.
//!
//! On a busy computer Claude may stand still for seconds. Then it reads at
//! once all that was typed meanwhile, and takes that for one paste: the Enter
//! and the keys that were to erase the message as well. So a message may turn
//! up in the input box later, next to another one or to Claude's mark for a
//! paste. Nobody could send anything any more if that counted as the text of
//! a person.

use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::input_box::InputBox;
use super::message::Message;

/// Claude has nothing more to read when it drew nothing for so long. Shorter
/// than a message waits for an empty box.
const READ_BY_THEN: Duration = Duration::from_secs(3);
/// How long the box may go on showing a message that Claude has already.
pub(super) const EMPTY_WAIT: Duration = Duration::from_secs(30);
/// More than anybody sends to a Claude that doesn't move.
const MOST: usize = 8;

#[derive(Default)]
pub(super) struct LeftBehind {
    messages: Vec<Arc<Message>>,
    keys: Option<Keys>,
    /// Claude has it, and its box may still show it: on a busy computer it
    /// draws the empty one much later.
    entered: Option<(Arc<Message>, Instant)>,
    /// The last one that Claude took.
    sent: Option<Arc<Message>>,
}

/// The last keys of the app that nobody has seen an effect of.
struct Keys {
    /// How much Claude had drawn before.
    drawn: u64,
    at: Instant,
}

impl LeftBehind {
    pub(super) fn add(&mut self, message: &Arc<Message>) {
        if !self.messages.iter().any(|old| Arc::ptr_eq(old, message)) {
            self.messages.truncate(MOST - 1);
            self.messages.insert(0, message.clone());
        }
    }

    /// Claude has `message`, and `is_shown`: its box is not empty yet.
    pub(super) fn entered(&mut self, message: &Arc<Message>, is_shown: bool) {
        self.sent = Some(message.clone());
        self.entered = is_shown.then(|| (message.clone(), Instant::now()));
    }

    /// Whether the box only shows what Claude has already. Not for ever: what
    /// stands there then has come back.
    pub(super) fn is_entered(&self, shown: &InputBox) -> bool {
        let entered = self.entered.as_ref();
        entered.is_some_and(|(old, at)| at.elapsed() < EMPTY_WAIT && shown.is_from(old))
    }

    /// Somebody stopped Claude. It puts a message that it had not answered at
    /// all back into its box.
    pub(super) fn stopped(&mut self) {
        self.entered = None;
    }

    /// Whether the box has the message that Claude took last. Then it goes to
    /// those that the app takes out.
    pub(super) fn has_come_back(&mut self, shown: &InputBox) -> bool {
        let back = self.sent.take_if(|sent| shown.holds(sent));
        if let Some(message) = &back {
            self.add(message);
        }
        back.is_some()
    }

    /// Keys went to Claude after it had drawn so much.
    pub(super) fn typed(&mut self, drawn: u64) {
        let at = Instant::now();
        self.keys = Some(Keys { drawn, at });
    }

    /// Whether the box is what the last keys made of it. More of them before
    /// that would only join what waits to be read.
    pub(super) fn is_settled(&self, drawn: u64) -> bool {
        let keys = self.keys.as_ref();
        keys.is_none_or(|keys| drawn > keys.drawn || keys.at.elapsed() >= READ_BY_THEN)
    }

    /// Whether the app wrote all that `shown` has. `typed`: a person typed
    /// something there, too.
    pub(super) fn is_all_of(&self, shown: &InputBox, typed: bool) -> bool {
        self.messages.iter().any(|message| shown.holds(message))
            || !typed && shown.is_made_of(&self.messages)
            || !typed && self.messages.iter().any(|message| shown.is_from(message))
    }

    /// The box is empty.
    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_once_claude_draws_or_after_a_while() {
        let mut left = LeftBehind::default();
        assert!(left.is_settled(0));
        left.typed(100);
        assert!(!left.is_settled(100));
        assert!(left.is_settled(101));
        left.keys.as_mut().unwrap().at -= READ_BY_THEN;
        assert!(left.is_settled(100));
        left.typed(100);
        left.forget();
        assert!(left.is_settled(100));
    }

    #[test]
    fn what_claude_has_may_come_back() {
        let shown = |text: &str| {
            let rows: Vec<String> = ["─────", &format!("❯ {text}"), "─────"]
                .map(str::to_string)
                .into();
            let bright = rows.clone();
            let marks = vec![None; rows.len()];
            let screen = super::super::grid::Screen {
                rows,
                bright,
                marks,
            };
            InputBox::read(&screen).unwrap()
        };
        let message = Arc::new(Message::new("do it now"));
        let mut left = LeftBehind::default();
        left.entered(&message, true);
        assert!(left.is_entered(&shown("do it now")));
        assert!(!left.is_entered(&shown("something else")));
        // It has had the time to draw an empty box.
        left.entered.as_mut().unwrap().1 -= EMPTY_WAIT;
        assert!(!left.is_entered(&shown("do it now")));

        left.entered(&message, true);
        left.stopped();
        assert!(!left.is_entered(&shown("do it now")));
        assert!(!left.has_come_back(&shown("do it now, please")));
        assert!(left.has_come_back(&shown("do it now")));
        assert!(left.is_all_of(&shown("do it now"), true));
    }

    #[test]
    fn it_keeps_the_newest() {
        let mut left = LeftBehind::default();
        let messages: Vec<_> = (0..MOST + 2)
            .map(|n| Arc::new(Message::new(&format!("message {n}"))))
            .collect();
        for message in &messages {
            left.add(message);
            left.add(message);
        }
        assert_eq!(left.messages.len(), MOST);
        assert!(Arc::ptr_eq(&left.messages[0], &messages[MOST + 1]));
    }
}
