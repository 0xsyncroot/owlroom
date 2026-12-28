use super::super::input::InputTracker;
use super::*;

struct Room {
    senders: Senders,
    start: Moment,
    asking: bool,
}

impl Room {
    fn new() -> Self {
        Self {
            senders: Senders::default(),
            start: Moment::now(),
            asking: false,
        }
    }

    fn at(&self, ms: u64) -> Moment {
        Moment {
            at: self.start.at + Duration::from_millis(ms),
            ms,
        }
    }

    fn types(&mut self, name: &str, keys: &str, ms: u64) {
        let (viewer, now) = (Viewer::new(name, name, "Dev"), self.at(ms));
        let at = match self.asking {
            true => Keyboard::Question,
            false => Keyboard::Prompt,
        };
        self.senders.row = 40;
        InputTracker::default().feed(keys.as_bytes(), |key| {
            self.senders.key(key, &viewer, at, now);
        });
    }

    fn sends(&mut self, name: &str, prompt: &str, ms: u64) {
        let now = self.at(ms);
        self.senders
            .sending(prompt, &Viewer::new(name, name, ""), now);
    }

    /// Claude's hook for `prompt`: the name, and when it was sent.
    fn got(&mut self, prompt: &str, ms: u64) -> Option<(String, u64)> {
        let now = self.at(ms);
        let (viewer, at) = self.senders.take(prompt, now)?;
        Some((viewer.name, at.ms))
    }
}

fn sent(name: &str, ms: u64) -> Option<(String, u64)> {
    Some((name.to_string(), ms))
}

#[test]
fn whoever_presses_enter_sent_it() {
    let mut room = Room::new();
    room.types("Mai", "sửa lô", 0);
    room.types("Binh", "\x7fỗi\r", 10);
    assert_eq!(room.got("sửa lỗi", 50), sent("Binh", 10));
    assert_eq!(room.got("sửa lỗi", 60), None, "one Enter, one prompt");
}

#[test]
fn two_prompts_at_once_keep_their_names_in_any_order() {
    for first in [0, 1] {
        let mut room = Room::new();
        room.types("Mai", "một\r", 0);
        room.types("Binh", "\x1b[200~hai\r\nba\x1b[201~\r", 10);
        let mut hooks = [
            ("một", sent("Mai", 0)),
            (
                "\n\n<pasted_content id=\"1\">\nhai\nba\n</pasted_content id=\"1\">\n",
                sent("Binh", 10),
            ),
        ];
        hooks.rotate_left(first);
        for (prompt, sender) in hooks {
            assert_eq!(room.got(prompt, 40), sender);
        }
    }
}

#[test]
fn an_enter_that_sends_nothing_is_not_mistaken_for_one() {
    let mut room = Room::new();
    // A command, a shell line, an answer to Claude, a continued line.
    room.types("Mai", "/cost\r", 0);
    room.types("Mai", "!ls\r", 1);
    room.asking = true;
    room.types("Mai", "\x1b[B\r", 2);
    room.asking = false;
    room.types("Mai", "x\\\r", 3);
    room.types("Binh", "\x1b[Dy\r", 4);
    assert_eq!(room.got("x\ny", 50), sent("Binh", 4));
    // Its own command does belong to Mai.
    room.types("Mai", "/mi\r", 60);
    assert_eq!(room.got("/mine", 90), sent("Mai", 60));
    // Nobody: Claude woke itself up.
    let mut room = Room::new();
    assert_eq!(room.got("check the build", 5), None);
    room.types("Mai", "/cost\r", 10);
    assert_eq!(room.got("check the build", 20), None);
    room.types("Mai", "\x1b[A\r", 30);
    assert_eq!(room.got("check the build", 30_000), None);
}

#[test]
fn nobody_is_named_when_it_could_be_two_people() {
    let mut room = Room::new();
    room.types("Mai", "\x1b[A\r", 0);
    room.types("Binh", "\x1b[A\r", 10);
    assert_eq!(room.got("from the history", 40), None);

    // One person, whatever keys: them.
    let mut room = Room::new();
    room.types("Mai", "look at @fo\r", 0);
    room.types("Mai", "please\r", 900);
    assert_eq!(
        room.got("look at @src/foo.rs please", 950),
        sent("Mai", 900)
    );
}

#[test]
fn a_prompt_sent_by_the_app_is_known_by_its_words() {
    let mut room = Room::new();
    room.sends("Lan", "run the\n tests", 0);
    room.types("Mai", "hello\r", 30_000);
    assert_eq!(room.got("run the\n tests", 40_000), sent("Lan", 0));
    assert_eq!(room.got("hello", 40_001), None, "too long ago");
    room.sends("Lan", "again", 50_000);
    assert_eq!(room.got("something else", 50_010), None);
}

#[test]
fn a_long_prompt_is_known_by_its_beginning() {
    let mut room = Room::new();
    let long = "việc dài ".repeat(20_000);
    room.types("Mai", &format!("\x1b[200~{long}\x1b[201~\r"), 0);
    room.types("Binh", "x\r", 1);
    assert_eq!(room.got(&clean_prompt(&long), 40), sent("Mai", 0));
}

#[test]
fn escape_on_an_empty_line_changes_nothing() {
    let mut room = Room::new();
    room.types("Binh", "\x1b[A\r", 0);
    room.types("Mai", "\x1b", 1);
    room.types("Mai", "\x1b[I\x1b[Zgo\r", 2);
    assert_eq!(room.got("go", 40), sent("Mai", 2));
}

#[test]
fn a_draft_is_text_that_nobody_sent_yet() {
    let draft = |keys: &str| {
        let mut room = Room::new();
        for keys in keys.split('|') {
            room.types("Mai", keys, 0);
        }
        room.senders.has_draft()
    };
    for keys in [
        "half a tho",
        " ",
        "ab\x7f",
        "\x1b[200~pasted\x1b[201~",
        "sent\rnot sent",
        // From the history, or completed: something is there.
        "\x1b[A",
        "\t",
        "text|\x1b",
        // Goes on in the next line.
        "one\\\r",
        "one\\\rtwo\x15",
    ] {
        assert!(draft(keys), "{keys:?}");
    }
    for keys in [
        "",
        "sent\r",
        "ab\x7f\x7f\x7f",
        "\u{1ec7}\x7f",
        "left\x03",
        "erased\x15",
        "\x1b[A\x15",
        "one\\\rtwo\x15\x15\x15",
        // Only looking, or stopping Claude.
        "\x1b|\x1b[I\x1b[O\x1b[<0;3;4M\x1b[5~",
    ] {
        assert!(!draft(keys), "{keys:?}");
    }
    let long = "word ".repeat(30);
    assert!(draft(&format!("{long}\x15")), "one row of several");
    assert!(!draft(&format!("{long}{}", "\x15".repeat(6))));
}

#[test]
fn choosing_an_answer_leaves_no_draft() {
    let mut room = Room::new();
    room.asking = true;
    room.types("Mai", "\x1b[B\x1b[B1", 0);
    assert!(!room.senders.has_draft());
    // Text goes to the input line, also under a question.
    room.types("Mai", "wait", 1);
    assert!(room.senders.has_draft());
}

#[test]
fn a_draft_ends_when_claude_has_it() {
    let mut room = Room::new();
    room.types("Mai", "fix it", 0);
    assert_eq!(room.got("the build is done", 5), None);
    assert!(room.senders.has_draft());
    // Sent with a key we don't know.
    assert_eq!(room.got("please fix it", 9), None);
    assert!(!room.senders.has_draft());
}

/// The host starts to type right after somebody else's Enter.
#[test]
fn a_draft_survives_the_message_of_somebody_else() {
    let mut room = Room::new();
    room.sends("Mai", "please fix the login", 0);
    room.types("Host", "fix", 1);
    assert_eq!(room.got("please fix the login", 5), sent("Mai", 0));
    assert!(room.senders.has_draft());
    assert_eq!(room.senders.taken, 1);
}

/// Codex says what it got before it begins, and once more later.
#[test]
fn who_sent_it_can_be_asked_before_it_is_taken() {
    let mut room = Room::new();
    room.sends("Mai", "fix the login", 0);
    room.types("Binh", "and the tests\r", 5);
    let ahead = |room: &mut Room, prompt: &str, ms| {
        let now = room.at(ms);
        let found = room.senders.ahead(prompt, now);
        found.map(|(viewer, at)| (viewer.name, at.ms))
    };
    for _ in 0..2 {
        let binh = Some(("Binh".to_string(), 5));
        assert_eq!(ahead(&mut room, "and the tests", 6), binh);
    }
    assert_eq!(room.got("and the tests", 7), sent("Binh", 5));
    assert_eq!(ahead(&mut room, "and the tests", 8), None);
    // One that the app sent may wait for long.
    let mai = Some(("Mai".to_string(), 0));
    assert_eq!(ahead(&mut room, "fix the login", 60_000), mai);
    assert_eq!(room.got("fix the login", 60_001), sent("Mai", 0));
}
