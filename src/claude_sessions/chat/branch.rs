//! Which lines of a transcript still belong to the conversation. After a
//! rewind the ones that were taken back stay in the file.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::row::{Item, Row};
use super::{Body, NoteKind};

/// Where a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct At {
    turn: u32,
    line: u32,
}

#[derive(Clone, Copy)]
struct Known {
    at: At,
    /// The last line with something to see on the way to this one.
    tip: u32,
}

struct Turn {
    /// It goes on after this line of an earlier one.
    after: Option<At>,
    tip: u32,
}

/// All lines read so far, a few bytes for each.
#[derive(Default)]
pub(super) struct Branches {
    lines: HashMap<u64, Known>,
    turns: Vec<Turn>,
    count: u32,
    now: u32,
}

fn key(uuid: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    uuid.hash(&mut hasher);
    hasher.finish()
}

/// Claude shortened what it remembers, and nothing was taken back.
fn is_compacted(row: &Row) -> bool {
    let compacted = NoteKind::Compacted;
    row.items.iter().any(|item| {
        matches!(item, Item::Entry(entry)
            if matches!(entry.body, Body::Note { note, .. } if note == compacted))
    })
}

impl Branches {
    /// The place of a new line, and whether it leaves others behind.
    pub(super) fn add(&mut self, row: &Row) -> (At, bool) {
        self.count += 1;
        let line = self.count;
        let parent = row.parent.as_deref();
        let known = parent.and_then(|uuid| self.lines.get(&key(uuid)).copied());
        let mut rewound = false;
        if self.turns.is_empty() || row.starts_turn {
            // Whatever follows a line that isn't there goes on at the end.
            let end = At {
                turn: self.now,
                line: u32::MAX,
            };
            let after = match known {
                Some(parent) if self.is_end(parent) || is_compacted(row) => Some(At {
                    line: u32::MAX,
                    ..parent.at
                }),
                Some(parent) => Some(parent.at),
                None => parent.map(|_| end),
            };
            let after = after.filter(|_| !self.turns.is_empty());
            rewound = !self.turns.is_empty() && after != Some(end);
            self.turns.push(Turn { after, tip: line });
            self.now = self.turns.len() as u32 - 1;
        }
        let turn = match known {
            Some(parent) if !row.starts_turn => parent.at.turn,
            _ => self.now,
        };
        let is_seen = |item: &Item| !matches!(item, Item::Result(_));
        let tip = match known {
            Some(parent) if !row.starts_turn && !row.items.iter().any(is_seen) => parent.tip,
            _ => line,
        };
        let newest = &mut self.turns[turn as usize].tip;
        *newest = tip.max(*newest);
        let at = At { turn, line };
        self.lines.insert(key(&row.uuid), Known { at, tip });
        (at, rewound)
    }

    /// Nothing to see comes after it in its turn. With several tools at once
    /// only one of them leads on.
    fn is_end(&self, line: Known) -> bool {
        self.turns[line.at.turn as usize].tip <= line.tip
    }

    /// For telling which lines belong to the conversation as it is now.
    pub(super) fn current(&self) -> impl Fn(At) -> bool + use<> {
        let mut ends = HashMap::new();
        let mut at = (!self.turns.is_empty()).then_some(At {
            turn: self.now,
            line: u32::MAX,
        });
        while let Some(end) = at {
            // A line can only follow an earlier one, so this ends.
            ends.insert(end.turn, end.line);
            at = self.turns[end.turn as usize].after;
        }
        move |at| ends.get(&at.turn).is_some_and(|end| at.line <= *end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lines(Branches, u32);

    impl Lines {
        fn add(&mut self, uuid: &str, parent: Option<&str>, starts_turn: bool) -> (At, bool) {
            self.1 += 1;
            let entry = super::super::ChatEntry {
                id: String::new(),
                at_ms: 0,
                prompt_id: None,
                body: super::super::Body::Text {
                    text: String::new(),
                },
            };
            self.0.add(&Row {
                uuid: uuid.into(),
                parent: parent.map(str::to_string),
                starts_turn,
                items: vec![Item::Entry(entry)],
                ..Row::default()
            })
        }
    }

    #[test]
    fn a_rewind_leaves_what_came_after_it() {
        let mut lines = Lines(Branches::default(), 0);
        let (first, _) = lines.add("a", None, true);
        let (said, _) = lines.add("b", Some("a"), false);
        let (second, rewound) = lines.add("c", Some("b"), true);
        assert!(!rewound);
        let (more, _) = lines.add("d", Some("c"), false);
        let is_in = lines.0.current();
        assert!([first, said, second, more].into_iter().all(is_in));

        let (other, rewound) = lines.add("e", Some("b"), true);
        assert!(rewound);
        let is_in = lines.0.current();
        assert!([first, said, other].into_iter().all(&is_in));
        assert!(![second, more].into_iter().any(&is_in));

        // And once more, to the very first message.
        let (new, rewound) = lines.add("f", None, true);
        assert!(rewound);
        let is_in = lines.0.current();
        assert!(is_in(new) && !is_in(first) && !is_in(other));
    }

    #[test]
    fn half_a_turn_can_be_taken_back() {
        let mut lines = Lines(Branches::default(), 0);
        lines.add("a", None, true);
        let (kept, _) = lines.add("b", Some("a"), false);
        let (gone, _) = lines.add("c", Some("b"), false);
        let (_, rewound) = lines.add("d", Some("b"), true);
        assert!(rewound);
        let is_in = lines.0.current();
        assert!(is_in(kept) && !is_in(gone));
    }

    #[test]
    fn a_line_after_one_that_is_missing_goes_on() {
        let mut lines = Lines(Branches::default(), 0);
        let (first, _) = lines.add("a", None, true);
        let (_, rewound) = lines.add("c", Some("b"), true);
        assert!(!rewound && lines.0.current()(first));
    }
}
