//! Going back, with a stand-in for Claude that draws the list of the real one
//! and does what its keys ask for.

use std::io::{Read, Write};

use serde_json::json;

use super::chat_tests::{Claude, line, rig_of, write_line};
use super::*;
use crate::claude_sessions::chat::{Body, Point};
use crate::claude_sessions::rewind::{NO_FILES, NOT_IN_LIST, Restore};

/// What is typed goes to `input`, and `screen` is what the terminal shows.
const SCRIPT: &str = "mkfifo screen; (cat screen) & exec cat > input";

enum Page {
    Box(String),
    List(usize),
    Choice(usize),
}

struct Menu {
    typed: std::fs::File,
    screen: std::fs::File,
    page: Page,
    /// The oldest first, and whether Claude changed files after it.
    rows: Vec<(&'static str, bool)>,
    chosen: Arc<Mutex<Vec<String>>>,
}

impl Menu {
    fn draws(&mut self) {
        let shown = match &self.page {
            Page::Box(text) => format!("────────\r\n❯ {text}\r\n────────"),
            Page::List(at) => {
                let mark = |n: usize| if n == *at { '❯' } else { ' ' };
                let row = |(n, (text, _)): (usize, &(&str, bool))| {
                    format!("  {} {text}\r\n    No code changes\r\n\r\n", mark(n))
                };
                let rows: String = self.rows.iter().enumerate().map(row).collect();
                let end = mark(self.rows.len());
                format!(
                    "▔▔▔▔▔▔▔▔\r\n  Rewind\r\n\r\n  Restore the code and/or conversation to the \
                     point before…\r\n\r\n{rows}  {end} (current)\r\n"
                )
            }
            Page::Choice(at) => {
                let (text, has_files) = self.rows[*at];
                let options = match has_files {
                    true => {
                        "1. Restore code and conversation\r\n    2. Restore conversation\r\n    \
                             3. Restore code\r\n    4. Never mind"
                    }
                    false => "1. Restore conversation\r\n    2. Never mind",
                };
                format!(
                    "▔▔▔▔▔▔▔▔\r\n  Rewind\r\n\r\n  Restore to the point before you sent this \
                     message:\r\n\r\n  │ {text}\r\n  │ (9s ago)\r\n\r\n  ❯ {options}\r\n"
                )
            }
        };
        let shown = format!("\x1b[?2004h\x1b[H\x1b[J{shown}");
        self.screen.write_all(shown.as_bytes()).unwrap();
    }

    fn takes(&mut self, keys: &str) -> usize {
        let end = self.rows.len();
        match (&mut self.page, keys) {
            (Page::Box(text), _) if keys.starts_with("\x1b[200~") => {
                let Some((paste, _)) = keys[6..].split_once("\x1b[201~") else {
                    return 0;
                };
                text.push_str(paste);
                12 + paste.len()
            }
            (Page::Box(text), _) if keys.starts_with('\r') => {
                assert_eq!(text, "/rewind");
                self.page = Page::List(end);
                1
            }
            (Page::Box(text), _) if keys.starts_with('\x15') => {
                text.clear();
                1
            }
            (Page::List(at), _) if keys.starts_with("\x1b[A") => {
                *at = at.saturating_sub(1);
                3
            }
            (Page::List(at), _) if keys.starts_with('\r') => {
                self.page = Page::Choice(*at);
                1
            }
            (Page::List(_), "\x1b") => {
                self.page = Page::Box(String::new());
                1
            }
            (Page::Choice(at), "\x1b") => {
                self.page = Page::List(*at);
                1
            }
            (Page::Choice(at), _) => {
                let text = self.rows[*at].0;
                lock(&self.chosen).push(format!("{} {text} at {at}", &keys[..1]));
                self.page = Page::Box(text.to_string());
                1
            }
            _ => panic!("{keys:?}"),
        }
    }
}

struct Room {
    rig: Rig,
    id: String,
    claude: Claude,
    transcript: PathBuf,
    chosen: Arc<Mutex<Vec<String>>>,
}

impl Room {
    async fn new(rows: &[(&'static str, bool)]) -> Self {
        let (rig, id) = rig_of(SCRIPT);
        super::history_tests::enter(&rig, &id, LOCAL_VIEWER).await;
        let claude = Claude::of(&rig).await;
        let transcript = claude.transcript("one.jsonl");
        for (n, (text, _)) in (0u32..).zip(rows) {
            write_line(&transcript, line("user", 2 * n + 1, json!(text)));
            let answer = json!([{"type": "text", "text": "Pong"}]);
            write_line(&transcript, line("assistant", 2 * n + 2, answer));
        }
        claude.starts(&transcript).await;
        claude.note(json!({"event": "Stop"})).await;
        let both = ["screen", "input"];
        until("the program", || {
            both.iter().all(|name| rig.file(name).exists())
        })
        .await;
        let chosen = Arc::new(Mutex::new(Vec::new()));
        let mut menu = Menu {
            typed: std::fs::File::open(rig.file("input")).unwrap(),
            screen: std::fs::File::options()
                .write(true)
                .open(rig.file("screen"))
                .unwrap(),
            page: Page::Box(String::new()),
            rows: rows.to_vec(),
            chosen: chosen.clone(),
        };
        menu.draws();
        std::thread::spawn(move || {
            let mut keys = Vec::new();
            while menu.typed.read_to_end(&mut keys).is_ok() {
                while !keys.is_empty() {
                    let used = menu.takes(&String::from_utf8_lossy(&keys));
                    if used == 0 {
                        break;
                    }
                    keys.drain(..used);
                    menu.draws();
                }
                std::thread::sleep(Duration::from_millis(3));
            }
        });
        let room = Self {
            rig,
            id,
            claude,
            transcript,
            chosen,
        };
        until("the box", || room.has_empty_box()).await;
        room
    }

    fn has_empty_box(&self) -> bool {
        let shown = self.rig.sessions.hub.input_box(&self.id);
        shown.is_some_and(|shown| shown.is_empty())
    }

    async fn points(&self) -> Vec<Point> {
        let points = self.rig.sessions.rewind_points(&self.id).await;
        points.unwrap().found
    }

    async fn goes_back(&self, nth: usize, what: Restore) -> Result<String, String> {
        let point = &self.points().await[nth].id;
        let me = Viewer::new(LOCAL_VIEWER, "", "");
        let back = self.rig.sessions.rewind(&self.id, &me, point, what).await;
        back.map(|back| back.text)
    }

    async fn chat(&self) -> Vec<String> {
        let (out, _changes) = out_channel();
        let me = Viewer::new(LOCAL_VIEWER, "", "");
        let page = self
            .rig
            .sessions
            .open_chat(&self.id, &me, Default::default(), out);
        let entries = page.await.unwrap().entries.into_iter();
        let texts = entries.filter_map(|entry| match entry.body {
            Body::Prompt { text, .. } => Some(text),
            _ => None,
        });
        texts.collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_message_that_was_meant_is_chosen_among_equal_ones() {
    let room = Room::new(&[
        ("go on", false),
        ("more", false),
        ("go on", false),
        ("go on", true),
    ])
    .await;
    let back = room.goes_back(2, Restore::Talk).await;
    // The oldest of all is the first one in Claude's list.
    assert_eq!(back.as_deref(), Ok("more"));
    assert_eq!(*lock(&room.chosen), ["1 more at 1"]);
    assert_eq!(room.chat().await, ["go on"]);
    assert!(room.has_empty_box());
    // The next message goes on from there.
    let mut next = line("user", 9, json!("other"));
    next["parentUuid"] = json!("u2");
    write_line(&room.transcript, next);
    assert_eq!(room.chat().await, ["go on", "other"]);
    room.rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn files_go_back_only_when_that_was_asked_for() {
    let room = Room::new(&[("go on", false), ("go on", true), ("more", false)]).await;
    let refused = room.goes_back(0, Restore::Files).await;
    assert_eq!(refused.unwrap_err(), NO_FILES);
    assert!(room.has_empty_box(), "its list is closed");
    assert_eq!(room.goes_back(1, Restore::Files).await.as_deref(), Ok(""));
    assert_eq!(*lock(&room.chosen), ["3 go on at 1"]);
    assert_eq!(room.chat().await, ["go on", "go on", "more"]);
    room.rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_chosen_when_the_list_lacks_the_message() {
    let room = Room::new(&[("one", false), ("two", false)]).await;
    // It is in the conversation, but not in Claude's list.
    let mut row = line("user", 5, json!("three"));
    row["parentUuid"] = json!("u4");
    write_line(&room.transcript, row);
    let refused = room.goes_back(0, Restore::Talk).await;
    assert_eq!(refused.unwrap_err(), NOT_IN_LIST);
    assert!(lock(&room.chosen).is_empty());
    assert!(room.has_empty_box());
    assert_eq!(room.chat().await, ["one", "two", "three"]);
    // Nor while Claude works or for people elsewhere.
    let point = &room.points().await[0].id;
    let mai = Viewer::new("mai", "Mai", "");
    let refused = room
        .rig
        .sessions
        .rewind(&room.id, &mai, point, Restore::Talk);
    assert!(refused.await.is_err());
    let asks = json!({"event": "PermissionRequest", "reason": "confirm", "detail": "Bash"});
    room.claude.note(asks).await;
    until("the question", || {
        let live = room.rig.sessions.hub.get(&room.id).unwrap();
        live.waiting
            .is_some_and(|waiting| waiting.reason.needs_answer())
    })
    .await;
    assert!(room.goes_back(0, Restore::Talk).await.is_err());
    room.rig.sessions.stop_all().await;
}
