//! Taking a waiting message back, with a stand-in for a Claude that works all
//! the time: it draws its input box and keeps a queue like the real one.

use super::chat_tests::{Claude, line, rig_of, write_line};
use super::*;
use crate::claude_sessions::take_back::{ALREADY_READ, NOT_YOURS, TakenBack};
use serde_json::json;
use std::io::{Read, Write};

#[path = "outbox_tests.rs"]
mod outbox_tests;
#[path = "side_panel_tests.rs"]
mod side_panel_tests;

/// What is typed goes to `input`, and `screen` is what the terminal shows.
const SCRIPT: &str = "mkfifo screen; (cat screen) & exec cat > input";

struct Busy {
    typed: std::fs::File,
    screen: std::fs::File,
    transcript: PathBuf,
    /// Not yet read to its end.
    keys: Vec<u8>,
    text: String,
    queue: Vec<String>,
    /// It reads no further than the next Enter.
    stops_at_enter: bool,
    /// The panel of a side question, in place of the input box.
    panel: Option<String>,
}

impl Busy {
    fn new(rig: &Rig, transcript: &Path) -> Self {
        let screen = std::fs::File::options()
            .write(true)
            .open(rig.file("screen"));
        let mut busy = Self {
            typed: std::fs::File::open(rig.file("input")).unwrap(),
            screen: screen.unwrap(),
            transcript: transcript.to_path_buf(),
            keys: Vec::new(),
            text: String::new(),
            queue: Vec::new(),
            stops_at_enter: false,
            panel: None,
        };
        busy.draws();
        busy
    }

    fn draws(&mut self) {
        if let Some(panel) = &self.panel {
            let line = "▔".repeat(100);
            let shown = format!("\x1b[H\x1b[J● Done\r\n{line}\r\n{panel}");
            return self.screen.write_all(shown.as_bytes()).unwrap();
        }
        let text = self.text.replace('\n', "\r\n  ");
        let shown = format!("\x1b[?2004h\x1b[H\x1b[J────────\r\n❯ {text}\r\n────────");
        self.screen.write_all(shown.as_bytes()).unwrap();
    }

    fn notes(&self, what: &str, text: Option<&str>) {
        let at = chrono::Utc::now().to_rfc3339();
        let mut row = json!({"type": "queue-operation", "operation": what, "timestamp": at});
        if let Some(text) = text {
            row["content"] = json!(text);
        }
        write_line(&self.transcript, row);
    }

    fn takes_keys(&mut self) {
        self.typed.read_to_end(&mut self.keys).unwrap();
        while !self.keys.is_empty() {
            let keys = String::from_utf8_lossy(&self.keys).into_owned();
            let used = if self.panel.is_some() {
                // Any other key would do something else there.
                assert!(keys.starts_with(' '), "{keys:?}");
                self.panel = None;
                1
            } else if let Some(paste) = keys.strip_prefix("\x1b[200~") {
                let Some((text, _)) = paste.split_once("\x1b[201~") else {
                    return;
                };
                self.text += &text.replace('\r', "\n");
                12 + text.len()
            } else if keys.starts_with("\x1b[A") {
                for text in std::mem::take(&mut self.queue) {
                    self.notes("popAll", Some(&text));
                    self.text += if self.text.is_empty() { "" } else { "\n" };
                    self.text += &text;
                }
                3
            } else if keys.starts_with('\x13') {
                // It can't put this text aside.
                1
            } else if keys.starts_with('\r') && self.stops_at_enter {
                return;
            } else if keys.starts_with('\r') {
                let text = std::mem::take(&mut self.text);
                self.notes("enqueue", Some(&text));
                self.queue.push(text);
                1
            } else if keys.starts_with('\x15') {
                let rest = self.text.rfind('\n').unwrap_or_default();
                self.text.truncate(rest);
                1
            } else {
                panic!("{keys:?}");
            };
            self.keys.drain(..used);
            self.draws();
        }
    }
}

/// A session with the chat open, where Claude works.
struct Room {
    rig: Rig,
    id: String,
    mai: Viewer,
    binh: Viewer,
    claude: Claude,
    busy: Arc<Mutex<Busy>>,
    _seen: Vec<Receiver<PtyOut>>,
}

impl Room {
    async fn new() -> Self {
        let (rig, id) = rig_of(SCRIPT);
        let (mai, seen) = super::history_tests::enter(&rig, &id, "Mai").await;
        let (binh, seen_too) = super::history_tests::enter(&rig, &id, "Binh").await;
        let claude = Claude::of(&rig).await;
        let transcript = claude.transcript("one.jsonl");
        write_line(&transcript, line("user", 1, json!("Go")));
        claude.starts(&transcript).await;
        let (out, chat) = out_channel();
        let opened = rig.sessions.open_chat(&id, &mai, Default::default(), out);
        opened.await.unwrap();
        let both = ["screen", "input"];
        until("the program", || {
            both.iter().all(|name| rig.file(name).exists())
        })
        .await;
        let busy = Arc::new(Mutex::new(Busy::new(&rig, &transcript)));
        let working = Arc::downgrade(&busy);
        std::thread::spawn(move || {
            while let Some(busy) = working.upgrade() {
                lock(&busy).takes_keys();
                drop(busy);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        Self {
            rig,
            id,
            mai,
            binh,
            claude,
            busy,
            _seen: vec![seen, seen_too, chat],
        }
    }

    async fn send(&self, who: &Viewer, text: &str) {
        let sent = self.rig.sessions.send_prompt(&self.id, text, who.clone());
        sent.await.unwrap();
    }

    /// What waits, as the chat shows it, once there are `count`.
    async fn queue(&self, count: usize) -> Vec<(String, Option<String>)> {
        let queue = || self.rig.sessions.chats.queue(&self.id);
        until("the queue", || queue().len() == count).await;
        queue().into_iter().map(|one| (one.text, one.by)).collect()
    }

    /// Whom the chat shows a waiting message of, and what it says. Only of
    /// other sessions and helpers.
    async fn of_claude(&self) -> Vec<(String, String)> {
        let (out, _chat) = out_channel();
        // Mai has it open all the time.
        let page = (self.rig.sessions).open_chat(&self.id, &self.binh, Default::default(), out);
        let queued = page.await.unwrap().current.queued.into_iter();
        queued
            .filter_map(|one| Some((one.from?, one.text)))
            .collect()
    }

    async fn take_back(&self, text: &str, by: &Viewer) -> Result<TakenBack, String> {
        self.rig.sessions.take_back(&self.id, text, by).await
    }
}

fn by(who: &Viewer, text: &str) -> (String, Option<String>) {
    (text.to_string(), Some(who.id.clone()))
}

#[tokio::test(flavor = "multi_thread")]
async fn one_message_is_taken_back_and_the_others_keep_their_order() {
    let room = Room::new().await;
    let (mai, binh) = (&room.mai, &room.binh);
    room.send(binh, "First").await;
    room.send(mai, "Wrong\nin two lines").await;
    room.send(binh, "Last").await;
    // Another session's message is not a person's to take back.
    let peer = "<agent-message from=\"lead\">\nHello\n</agent-message>";
    lock(&room.busy).notes("enqueue", Some(peer));
    let wrong = "Wrong\nin two lines";
    assert_eq!(
        room.queue(3).await,
        [by(binh, "First"), by(mai, wrong), by(binh, "Last")]
    );
    let of_claude = [("lead".to_string(), "Hello".to_string())];
    assert_eq!(room.of_claude().await, of_claude);

    assert_eq!(room.take_back(wrong, binh).await.unwrap_err(), NOT_YOURS);
    assert_eq!(
        room.take_back("Never sent", mai).await.unwrap_err(),
        ALREADY_READ
    );
    assert_eq!(lock(&room.busy).queue.len(), 3);

    let taken = room.take_back(wrong, mai).await.unwrap();
    assert_eq!(taken.text, wrong);
    assert!(taken.not_sent.is_empty());
    assert_eq!(lock(&room.busy).queue, ["First", "Last"]);
    let left = room.queue(2).await;
    assert_eq!(left, [by(binh, "First"), by(binh, "Last")]);
    assert_eq!(room.of_claude().await, of_claude);
    // It is written down in the background.
    let told = || {
        let all = lock(&room.rig.host.activity);
        all.iter()
            .filter(|a| a.kind == "message_taken_back")
            .count()
    };
    until("the note", || told() > 0).await;
    assert_eq!(told(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_claude_has_read_meanwhile_stays() {
    let room = Room::new().await;
    room.send(&room.mai, "Quick").await;
    room.queue(1).await;
    // Claude takes it, and its note has not arrived yet.
    lock(&room.busy).queue.clear();
    let taken = room.take_back("Quick", &room.mai).await;
    assert_eq!(taken.unwrap_err(), ALREADY_READ);
    lock(&room.busy).notes("dequeue", None);
    let transcript = lock(&room.busy).transcript.clone();
    write_line(&transcript, line("user", 2, json!("Quick")));
    room.queue(0).await;
    // The host may take back anybody's.
    room.send(&room.mai, "Slow").await;
    room.queue(1).await;
    let host = Viewer::new(LOCAL_VIEWER, "Host", "");
    assert_eq!(room.take_back("Slow", &host).await.unwrap().text, "Slow");
    assert!(lock(&room.busy).queue.is_empty());
}
