//! The chat of a session, with a script as Claude and its hooks over real
//! sockets.

use super::*;
use crate::claude_sessions::chat::{
    ASK_OVER, AskAnswer, Body, CHAT_CHANGED, ChatEvent, ChatPage, Opening,
};
use crate::claude_sessions::history::MAX_PROMPT_CHARS;
use serde_json::{Value, json};
use std::io::{Read, Write};

pub(super) struct Claude {
    port: u16,
    chat_token: String,
    notes: super::history_tests::Claude,
    config: PathBuf,
}

/// The one line of settings that a real launch would have.
fn hooks_argument() -> String {
    let hooks = crate::claude_sessions::chat::hooks();
    let hooks: Vec<_> = hooks.iter().map(|hook| (hook.event, &hook.run)).collect();
    json!(hooks).to_string()
}

fn rig(change: impl FnOnce(&mut FakeHost)) -> (Rig, String) {
    let script = "stty raw -echo; umask 077; printf '%s' \"$OWLROOM_CHAT_HOOK_AUTH\" > chat.new; \
                  mv chat.new chat; env > env.new; mv env.new env; ";
    super::history_tests::rig_with(script, |host| {
        let config = host.dir.join("config");
        host.env.push(("CLAUDE_CONFIG_DIR".into(), config.into()));
        let codex = host.dir.join("codex");
        host.env.push(("CODEX_HOME".into(), codex.into()));
        host.args.push(hooks_argument().into());
        change(host);
    })
}

/// One whose terminal does what `script` says.
pub(super) fn rig_of(script: &str) -> (Rig, String) {
    rig_with_args(script, &[])
}

/// The same with more arguments.
pub(super) fn rig_with_args(script: &str, args: &[&str]) -> (Rig, String) {
    rig(|host| {
        host.args.extend(args.iter().map(OsString::from));
        let echoing = host.script.find(ECHOING).expect("the script");
        host.script.replace_range(echoing.., script);
        host.paste = false;
    })
}

impl Claude {
    pub(super) async fn of(rig: &Rig) -> Self {
        let notes = super::history_tests::Claude::of(rig).await;
        let token = rig.file("chat");
        until("the token", || token.exists()).await;
        until("the environment", || rig.file("env").exists()).await;
        let settings = hooks_argument();
        let port = settings.split("127.0.0.1:").nth(1).unwrap();
        let port = port.split('/').next().unwrap().parse().unwrap();
        Self {
            port,
            chat_token: String::from_utf8(read(&token)).unwrap(),
            notes,
            config: rig.file("config"),
        }
    }

    pub(super) fn transcript(&self, name: &str) -> PathBuf {
        let dir = self.config.join("projects/-w");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    pub(super) async fn starts(&self, transcript: &Path) {
        let id = transcript.file_stem().unwrap().to_str().unwrap();
        let note = json!({"event": "SessionStart", "claude_session_id": id,
                          "transcript_path": transcript});
        self.notes.note(note).await;
    }

    pub(super) async fn note(&self, event: Value) {
        self.notes.note(event).await;
    }

    /// Call the HTTP hook. The connection stays open until it is dropped.
    pub(super) fn calls(&self, note: Value) -> std::net::TcpStream {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let (body, port, token) = (note.to_string(), self.port, &self.chat_token);
        let head = format!(
            "POST /claude-hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer \
             {token}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all((head + &body).as_bytes()).unwrap();
        stream
    }

    fn shows(&self, message: &str, delta: &str) {
        let note = json!({"hook_event_name": "MessageDisplay", "message_id": message,
                          "delta": delta});
        assert_eq!(reply(self.calls(note)), json!({}));
    }

    pub(super) fn asks(&self, tool: &str, input: Value) -> std::net::TcpStream {
        self.calls(
            json!({"hook_event_name": "PermissionRequest", "tool_name": tool,
                          "tool_input": input}),
        )
    }
}

pub(super) fn reply(mut stream: std::net::TcpStream) -> Value {
    let wait = Some(Duration::from_secs(10));
    stream.set_read_timeout(wait).unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    serde_json::from_str(body).unwrap()
}

pub(super) fn write_line(path: &Path, row: Value) {
    let file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(path);
    writeln!(file.unwrap(), "{row}").unwrap();
}

pub(super) fn line(kind: &str, n: u32, content: Value) -> Value {
    let at = chrono::Utc::now().to_rfc3339();
    let parent = (n > 1).then(|| format!("u{}", n - 1));
    json!({"type": kind, "uuid": format!("u{n}"), "parentUuid": parent, "timestamp": at,
           "promptId": "p1", "message": {"id": format!("m{n}"), "content": content}})
}

struct Watcher {
    viewer: Viewer,
    page: ChatPage,
    seen: Receiver<PtyOut>,
    seq: u64,
    /// Everything so far, as a client would show it.
    entries: Vec<Value>,
    now: Value,
}

async fn watch(rig: &Rig, id: &str, name: &str) -> Result<Watcher, String> {
    watch_as(rig, id, name, None).await
}

async fn watch_as(
    rig: &Rig,
    id: &str,
    name: &str,
    opening: Option<&str>,
) -> Result<Watcher, String> {
    let (out, seen) = out_channel();
    let viewer = Viewer::new(name, name, "BA");
    let opening = Opening {
        name: opening.map(str::to_string),
        only_added: true,
        ..Opening::default()
    };
    let page = rig.sessions.open_chat(id, &viewer, opening, out);
    let page = page.await?;
    let value = serde_json::to_value(&page).unwrap();
    Ok(Watcher {
        viewer,
        seq: page.seq,
        page,
        seen,
        entries: value["entries"].as_array().unwrap().clone(),
        now: value,
    })
}

impl Watcher {
    fn take(&mut self, event: &ChatEvent) {
        assert_eq!(event.epoch, self.page.epoch, "another conversation");
        assert_eq!(event.seq, self.seq + 1, "a gap");
        self.seq = event.seq;
        let had = self.now["live"]["text"].take();
        self.now = serde_json::to_value(event).unwrap();
        if let Some(after) = self.now["live"]["after"].as_u64() {
            let had = had.as_str().expect("there was a text");
            assert_eq!(had.encode_utf16().count() as u64, after);
            let added = self.now["live"]["text"].as_str().unwrap();
            self.now["live"]["text"] = json!(format!("{had}{added}"));
        }
        for entry in self.now["upserts"].as_array().unwrap() {
            let known = self.entries.iter_mut().find(|e| e["id"] == entry["id"]);
            match known {
                Some(known) => *known = entry.clone(),
                None => self.entries.push(entry.clone()),
            }
        }
    }

    async fn next(&mut self) -> Option<ChatEvent> {
        let wait = tokio::time::timeout(Duration::from_secs(10), self.seen.recv());
        match wait.await.expect("nothing new")? {
            PtyOut::Chat(out) => Some(out.event()?.clone()),
            other => panic!("{other:?}"),
        }
    }

    async fn until(&mut self, what: &str, ready: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready(self) {
            assert!(Instant::now() < deadline, "never: {what}: {}", self.now);
            let event = self.next().await.expect("still subscribed");
            self.take(&event);
        }
    }

    fn texts(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter_map(|e| e["text"].as_str())
            .collect()
    }
}

/// Older apps don't keep the text, so they get all of it each time.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_answer_is_not_sent_again_from_its_start() {
    let (rig, id) = rig(|_| {});
    let _terminal = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    claude.starts(&claude.transcript("c1.jsonl")).await;
    let mut binh = watch(&rig, &id, "Binh").await.unwrap();
    let (out, mut older) = out_channel();
    let an = Viewer::new("An", "An", "BA");
    let older_app = json!({"chat_session_id": id});
    let open = (rig.sessions).rpc("open_claude_chat", &older_app, &an, &out, false);
    assert_eq!(open.await.unwrap().unwrap()["live"], Value::Null);
    let (out, mut newer) = out_channel();
    let dung = Viewer::new("Dung", "Dung", "BA");
    let newer_app = json!({"chat_session_id": id, "only_added": true});
    let open = (rig.sessions).rpc("open_claude_chat", &newer_app, &dung, &out, false);
    open.await.unwrap().unwrap();

    let (mut all, mut to_binh, mut to_an) = (String::new(), 0, 0);
    let mut chi = None;
    for n in 0..60 {
        let line = format!("{n}. {}\n", "Xin chào 👋 ".repeat(20));
        claude.shows("a", &line);
        all += &line;
        while binh.now["live"]["text"] != all {
            let PtyOut::Chat(out) = binh.seen.recv().await.unwrap() else {
                panic!("not the chat")
            };
            to_binh += out.message().unwrap().len();
            binh.take(&out.event().unwrap().clone());
        }
        // Whoever comes in the middle has the beginning, too.
        if n == 30 {
            chi = Some(watch(&rig, &id, "Chi").await.unwrap());
        }
    }
    let mut chi = chi.unwrap();
    chi.until("all of it", |w| w.now["live"]["text"] == all)
        .await;
    let last = async {
        loop {
            let PtyOut::Chat(out) = older.recv().await.unwrap() else {
                panic!("not the chat")
            };
            to_an += out.message().unwrap().len();
            let live = out.event().unwrap().current.live.clone().unwrap();
            assert_eq!(live.after, None);
            assert!(all.starts_with(&live.text));
            if live.text == all {
                break;
            }
        }
    };
    let last = tokio::time::timeout(Duration::from_secs(5), last);
    last.await.expect("the whole text");
    let mut two = Vec::new();
    while two.len() < 2 {
        let PtyOut::Chat(out) = newer.recv().await.unwrap() else {
            panic!("not the chat")
        };
        two.push(out.event().unwrap().current.live.clone().unwrap());
    }
    assert!(two[0].after.is_none() && two[1].after.is_some());
    println!(
        "{} bytes of text: {to_binh} sent, before {to_an}",
        all.len()
    );
    assert!(to_binh < 3 * all.len(), "{to_binh}");
    assert!(to_an > 5 * to_binh, "{to_an}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_claude_writes_arrives_once_and_with_its_sender() {
    let (rig, id) = rig(|_| {});
    let (mai, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let mut binh = watch(&rig, &id, "Binh").await.unwrap();
    assert!(binh.page.entries.is_empty() && !binh.page.current.started);
    let first_epoch = binh.page.epoch;

    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    // Another conversation than the one that was looked for.
    let event = binh.next().await.unwrap();
    assert!(event.epoch > first_epoch && event.upserts.is_empty());
    let mut binh = watch(&rig, &id, "Binh").await.unwrap();

    let typed = rig.sessions.write(&id, &mai.id, "Xin chào\r".as_bytes());
    typed.await.unwrap();
    write_line(&transcript, line("user", 1, json!("Xin chào")));
    binh.until("the prompt", |w| w.texts() == ["Xin chào"])
        .await;
    // The history hears of it a little later.
    let note = json!({"event": "UserPromptSubmit", "prompt": "Xin chào", "prompt_id": "p1"});
    claude.notes.note(note).await;
    let sender = json!({"name": "Mai", "role": "BA", "color": mai.color});
    binh.until("the sender", |w| w.entries[0]["sender"] == sender)
        .await;
    assert_eq!(binh.now["started"], true);

    claude.shows("a", "One.\n");
    claude.shows("a", "\nTwo.");
    binh.until("live text", |w| w.now["live"]["text"] == "One.\n\nTwo.")
        .await;
    write_line(
        &transcript,
        line(
            "assistant",
            2,
            json!([{"type": "text", "text": "One.\n\nTwo."}]),
        ),
    );
    binh.until("the answer", |w| w.entries.len() == 2).await;
    assert_eq!(binh.now["live"], Value::Null, "not twice");

    // Somebody who comes now sees the same.
    let an = watch(&rig, &id, "An").await.unwrap();
    assert_eq!(an.entries, binh.entries);
    assert_eq!(an.page.epoch, binh.page.epoch);

    // And so does somebody who comes when Claude has ended.
    rig.sessions.stop(&id).await;
    let (epoch, before) = (binh.page.epoch, binh.entries[1]["id"].as_str().unwrap());
    let older = rig
        .sessions
        .load_chat(&id, epoch, before, None)
        .await
        .unwrap();
    assert_eq!(json!(older.entries), json!([binh.entries[0]]));
    let old = rig.sessions.load_chat(&id, 1, before, None).await;
    assert_eq!(old.unwrap_err(), CHAT_CHANGED);
    rig.sessions.viewer_left("An");
    rig.sessions.leave_chat(&id, "Binh", None).unwrap();
    until("nobody watches", || !rig.sessions.chats.is_watched(&id)).await;
    let later = watch(&rig, &id, "An").await.unwrap();
    assert_eq!(later.entries, binh.entries);
    assert!(!later.page.current.started);
}

/// Events come many times a second, and to everybody.
#[tokio::test(flavor = "multi_thread")]
async fn how_full_the_context_is_comes_with_each_event_and_what_fills_it_once() {
    let (rig, id) = rig(|_| {});
    let (_mai, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    let answer = |n, tokens: u64| {
        let mut row = line("assistant", n, json!([{"type": "text", "text": "Hi"}]));
        row["message"]["model"] = json!("claude-opus-5-6");
        row["message"]["usage"] = json!({"input_tokens": tokens});
        row
    };
    write_line(&transcript, answer(1, 40_000));
    let mut binh = watch(&rig, &id, "Binh").await.unwrap();
    let nothing_told = json!({"used": 40_000, "limit": null, "reported_at_ms": null});
    assert_eq!(binh.now["context"], nothing_told);

    let text = "## Context Usage\n\n**Model:** claude-opus-5-6  \n**Tokens:** 41k / 400k (10%)\n\n\
                ### Estimated usage by category\n\n| Category | Tokens | Percentage |\n|--|--|--|\n\
                | Messages | 41k | 10% |\n";
    let mut told = line("user", 2, json!(text));
    told["isMeta"] = json!(true);
    write_line(&transcript, told);
    let all = json!([{"name": "Messages", "tokens": 41_000}]);
    binh.until("the report", |w| w.now["context"]["report"]["parts"] == all)
        .await;
    assert_eq!(binh.now["context"]["limit"], 400_000);
    write_line(&transcript, answer(3, 42_000));
    binh.until("the next answer", |w| w.now["context"]["used"] == 42_000)
        .await;
    assert_eq!(binh.now["context"].get("report"), None, "once is enough");
    assert_eq!(binh.now["context"]["limit"], 400_000);
    let an = watch(&rig, &id, "An").await.unwrap();
    assert_eq!(an.now["context"]["report"]["parts"], all);

    // The next start of the app knows the limit.
    let db = rig.host.open_db().unwrap();
    let saved = || db.get_app_setting("claude_context_limits").unwrap();
    until("it is saved", || saved().is_some()).await;
    assert!(saved().unwrap().contains("|claude-opus-5-6\":["));
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_claude_that_was_sent_to_another_folder_says_where_it_is() {
    let (rig, id) = rig(|_| {});
    let (_mai, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    let mut n = 0;
    let mut says_in = |folder: &Path| {
        n += 1;
        let mut row = line("user", n, json!(format!("in {n}")));
        row["cwd"] = json!(folder);
        row["gitBranch"] = json!("main");
        write_line(&transcript, row);
    };
    let started_in = std::fs::canonicalize(&rig.host.dir).unwrap();
    says_in(&started_in.join("src"));
    let mut binh = watch(&rig, &id, "Binh").await.unwrap();
    assert_eq!(binh.now.get("moved_to"), None);
    says_in(Path::new("/elsewhere/shop"));
    let there = json!({"folder": "/elsewhere/shop", "branch": "main"});
    binh.until("the other folder", |w| w.now["moved_to"] == there)
        .await;
    says_in(&started_in);
    binh.until("the third one", |w| w.entries.len() == 3).await;
    assert_eq!(binh.now.get("moved_to"), None);
    rig.sessions.stop_all().await;
}

/// Claude shows the last line of a text when the command behind it is written,
/// too. The transcript has the text after that, but with the time when the
/// text was finished.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_before_a_long_command_is_not_shown_twice() {
    let (rig, id) = rig(|_| {});
    let (_mai, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    write_line(&transcript, line("user", 1, json!("What is new?")));
    let mut binh = watch(&rig, &id, "Binh").await.unwrap();
    let writes_a_command = || tokio::time::sleep(Duration::from_millis(1300));
    let text = |n, text: &str| line("assistant", n, json!([{"type": "text", "text": text}]));

    let row = text(2, "I look at git.");
    writes_a_command().await;
    claude.shows("a", "I look at git.");
    binh.until("live text", |w| w.now["live"]["text"] == "I look at git.")
        .await;
    write_line(&transcript, row);
    binh.until("the text", |w| w.entries.len() == 2).await;
    assert_eq!(binh.now["live"], Value::Null, "not twice");

    // Nobody reads along, and then somebody comes.
    rig.sessions.leave_chat(&id, "Binh", None).unwrap();
    until("nobody watches", || !rig.sessions.chats.is_watched(&id)).await;
    let row = text(3, "Now the tests.");
    writes_a_command().await;
    claude.shows("b", "Now the tests.");
    write_line(&transcript, row);
    let an = watch(&rig, &id, "An").await.unwrap();
    assert_eq!(an.entries.len(), 3);
    assert_eq!(an.now["live"], Value::Null, "not twice");
}

/// A client that opens the chat again is quicker than its own goodbye.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_leave_ends_only_what_it_belongs_to() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    write_line(&transcript, line("user", 1, json!("one")));
    claude.starts(&transcript).await;
    let leave = |opening| rig.sessions.leave_chat(&id, "Mai", opening).unwrap();
    let mut first = watch_as(&rig, &id, "Mai", Some("1")).await.unwrap();
    let mut second = watch_as(&rig, &id, "Mai", Some("2")).await.unwrap();
    leave(Some("1"));
    write_line(&transcript, line("user", 2, json!("two")));
    second
        .until("the next one", |w| w.texts() == ["one", "two"])
        .await;
    assert!(first.next().await.is_none(), "the first one is over");
    leave(Some("2"));
    assert!(second.next().await.is_none());

    // Left before it was open.
    leave(Some("3"));
    let mut third = watch_as(&rig, &id, "Mai", Some("3")).await.unwrap();
    assert_eq!(third.texts(), ["one", "two"]);
    assert!(third.next().await.is_none());
    until("nobody watches", || !rig.sessions.chats.is_watched(&id)).await;

    // An older client doesn't say which one.
    let mut last = watch_as(&rig, &id, "Mai", Some("4")).await.unwrap();
    leave(None);
    assert!(last.next().await.is_none());
    let long = "x".repeat(101);
    assert!(rig.sessions.leave_chat(&id, "Mai", Some(&long)).is_err());
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plan_is_as_private_as_its_session() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, LOCAL_VIEWER).await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    let mut said = line("user", 1, json!("plan it"));
    said["slug"] = json!("warm-red-fox");
    write_line(&transcript, said);
    claude.starts(&transcript).await;
    let (own, other) = (rig.file("warm-red-fox.md"), rig.file("cold-blue-fox.md"));
    std::fs::write(&own, "# Do it").unwrap();
    std::fs::write(&other, "# Secret").unwrap();
    let read = |path: &Path| rig.sessions.text_of_plan(path);
    assert_eq!(read(&own).as_deref(), Some("# Do it"));
    assert_eq!(read(&other), None);
    rig.sessions.set_shared(&id, false);
    assert_eq!(read(&own), None);
    // Not in the folder of the plans at all.
    let path = own.to_str().unwrap();
    for path in [path, "//host/s/.claude/plans/a.md"] {
        let read = rig.sessions.read_shared_plan(path).await;
        assert_eq!(read.unwrap_err(), NOT_FOUND);
    }
    rig.sessions.stop_all().await;
}

/// The host's own words never look like somebody else's.
#[tokio::test(flavor = "multi_thread")]
async fn who_sent_a_prompt_is_stored_with_it() {
    let (rig, id) = rig(|_| {});
    let db = rig.host.open_db().unwrap();
    // Nothing is added to a prompt later.
    let whole = "CREATE TRIGGER whole BEFORE UPDATE ON claude_session_prompts
                 BEGIN SELECT RAISE(ABORT, 'too late'); END";
    db.execute_batch(whole).unwrap();
    let (host, _terminal) = super::history_tests::enter(&rig, &id, LOCAL_VIEWER).await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    rig.sessions.write(&id, &host.id, b"mine\r").await.unwrap();
    write_line(&transcript, line("user", 1, json!("mine")));
    let unknown = |w: &Watcher, n: usize| w.entries[n]["unknown_sender"] == true;
    mai.until("the prompt", |w| w.texts() == ["mine"]).await;
    assert!(unknown(&mai, 0), "nobody said yet who sent it");
    let note = json!({"event": "UserPromptSubmit", "prompt": "mine", "prompt_id": "p1"});
    claude.notes.note(note).await;
    mai.until("who sent it", |w| !unknown(w, 0)).await;
    assert_eq!(mai.entries[0]["sender"], Value::Null, "the host");
    // One that no hook has told us of.
    let mut other = line("user", 2, json!("other"));
    other["promptId"] = json!("p2");
    write_line(&transcript, other);
    mai.until("the other", |w| w.texts() == ["mine", "other"])
        .await;
    assert!(unknown(&mai, 1));
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_resumes_a_conversation_is_called_like_it() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    claude.starts(&claude.transcript("new.jsonl")).await;
    let called = || {
        let session = rig.host.open_db().unwrap().get_chat_session(&id);
        session.unwrap().unwrap().name
    };
    assert_eq!(called(), "New chat");
    // Somebody had it in a terminal, long before there was this session.
    let old = claude.transcript("old.jsonl");
    let mut first = line("user", 1, json!("Fix the sale prices"));
    first["timestamp"] = json!("2026-01-05T10:00:00Z");
    write_line(&old, first);
    claude.starts(&old).await;
    until("the name", || called() == "Fix the sale prices").await;
    let mai = watch(&rig, &id, "Mai").await.unwrap();
    assert_eq!(mai.texts(), ["Fix the sale prices"]);
    assert_ne!(mai.entries[0]["unknown_sender"], true);

    let titled = claude.transcript("titled.jsonl");
    write_line(&titled, line("user", 1, json!("Hi")));
    write_line(&titled, json!({"type": "ai-title", "aiTitle": "Tax rules"}));
    claude.starts(&titled).await;
    until("the title", || called() == "Tax rules").await;
    // A new conversation has nothing to be called after.
    claude.starts(&claude.transcript("cleared.jsonl")).await;
    assert_eq!(called(), "Tax rules");
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_ends_with_its_claude() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    let run = json!([{"type": "tool_use", "id": "c", "name": "Bash", "input": {"command": "x"}}]);
    write_line(&transcript, line("user", 1, json!("go")));
    write_line(&transcript, line("assistant", 2, run));
    mai.until("the tool", |w| {
        w.entries.last().is_some_and(|e| e["status"] == "running")
    })
    .await;
    rig.sessions.stop(&id).await;
    mai.until("its end", |w| w.entries[1]["status"] == "failed")
        .await;
    let later = watch(&rig, &id, "An").await.unwrap();
    assert_eq!(later.entries, mai.entries);
    // Also when the next one has started.
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let later = watch(&rig, &id, "An").await.unwrap();
    assert_eq!(later.entries, mai.entries);
    rig.sessions.stop_all().await;
}

/// The same conversation, opened outside of the app.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_runs_on_in_another_terminal() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    rig.sessions.stop(&id).await;
    until("its end", || rig.sessions.get(&id).is_none()).await;
    let run = json!([{"type": "tool_use", "id": "c", "name": "Bash", "input": {"command": "x"}}]);
    let mut run = line("assistant", 2, run);
    let soon = chrono::Utc::now() + chrono::Duration::seconds(5);
    run["timestamp"] = json!(soon.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
    write_line(&transcript, run);
    let is = |w: &Watcher, status: &str| w.entries.last().is_some_and(|e| e["status"] == status);
    mai.until("the tool", |w| is(w, "running")).await;
    let later = watch(&rig, &id, "An").await.unwrap();
    assert!(is(&later, "running"), "{:?}", later.entries);
    // Nothing for so long: that one has ended, too.
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    let file = std::fs::File::options().append(true).open(&transcript);
    file.unwrap().set_modified(long_ago).unwrap();
    let later = watch(&rig, &id, "Ha").await.unwrap();
    assert!(is(&later, "failed"), "{:?}", later.entries);
    rig.sessions.stop_all().await;
}

/// The version before stored names only.
#[tokio::test(flavor = "multi_thread")]
async fn old_prompts_of_the_host_are_not_somebody_elses() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, LOCAL_VIEWER).await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    for (n, who) in [(1, "Host"), (2, "Mai")] {
        let row = line("user", n, json!(who));
        let at = chrono::DateTime::parse_from_rfc3339(row["timestamp"].as_str().unwrap());
        let add = format!(
            "INSERT INTO claude_session_prompts (chat_session_id, sent_at_ms, sender_name, text)
             VALUES ('{id}', {}, '{who}', '{who}')",
            at.unwrap().timestamp_millis()
        );
        rig.host.open_db().unwrap().execute_batch(&add).unwrap();
        write_line(&transcript, row);
    }
    claude.starts(&transcript).await;
    let page = watch(&rig, &id, "An").await.unwrap();
    assert_eq!(page.entries[0]["sender"], Value::Null, "the host");
    assert_eq!(page.entries[1]["sender"]["name"], "Mai");
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_conversation_is_a_new_epoch() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let (one, two) = (claude.transcript("c1.jsonl"), claude.transcript("c2.jsonl"));
    write_line(&one, line("user", 1, json!("old")));
    claude.starts(&one).await;
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    assert_eq!(mai.texts(), ["old"]);
    // Not a transcript, whatever a hook says.
    let secret = rig.file("secret.jsonl");
    write_line(&secret, line("user", 1, json!("secret")));
    claude.starts(&secret).await;
    // `/clear`: the new file comes with its first line.
    claude.starts(&two).await;
    let event = loop {
        let event = mai.next().await.unwrap();
        if event.epoch != mai.page.epoch {
            break event;
        }
    };
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    assert_eq!(mai.page.epoch, event.epoch);
    assert!(mai.entries.is_empty());
    write_line(&two, line("user", 1, json!("new")));
    mai.until("the new prompt", |w| w.texts() == ["new"]).await;
    // A restart with the same conversation is the same.
    rig.sessions.stop(&id).await;
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    write_line(&two, line("user", 2, json!("more")));
    mai.until("more", |w| w.texts() == ["new", "more"]).await;
    rig.sessions.stop_all().await;
}

fn colours() -> Value {
    json!({"questions": [{"question": "Which?", "header": "C", "multiSelect": false,
           "options": [{"label": "Red", "description": "d"}]}]})
}

fn red() -> AskAnswer {
    serde_json::from_value(json!({"type": "answers", "answers": {"Which?": "Red"}})).unwrap()
}

/// The person who was asked has nothing to do any more, however it ended.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_waited_for_after_a_question_is_over() {
    let (rig, id) = rig(|_| {});
    let sessions = &rig.sessions;
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let hieu = sessions.viewer_joined(Viewer::new("c1", "Hieu", "SA"));
    let claude = Claude::of(&rig).await;
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    let is_asked = || !sessions.get(&id).unwrap().waiting_for.is_empty();
    let ask = json!({"event": "PermissionRequest", "reason": "question", "detail": "Which?",
                     "said": "Which, @Hieu?"});

    let question = claude.asks("AskUserQuestion", colours());
    claude.notes.note(ask.clone()).await;
    until("Hieu is asked", is_asked).await;
    mai.until("the question", |w| w.now["ask"]["kind"] == "question")
        .await;
    let ask_id = mai.now["ask"]["id"].as_str().unwrap().to_string();
    let skip = serde_json::from_value(json!({"type": "deny", "message": null})).unwrap();
    sessions.answer_ask(&id, &hieu, &ask_id, skip).unwrap();
    let no = reply(question)["hookSpecificOutput"]["decision"].take();
    let why = no["message"].as_str().unwrap();
    let by = "The user answered no.\n\nOwlroom: this answer was given by Hieu (SA) from another";
    assert!(no["behavior"] == "deny" && why.starts_with(by), "{why}");
    assert!(!is_asked(), "skipped");

    claude.notes.note(ask).await;
    until("Hieu is asked again", is_asked).await;
    claude.notes.note(json!({"event": "Interrupt"})).await;
    until("stopped with Escape", || !is_asked()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_answer_reaches_claude() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    let question = claude.asks("AskUserQuestion", colours());
    let note = json!({"event": "PermissionRequest", "reason": "question", "detail": "Which?"});
    claude.notes.note(note).await;
    mai.until("the question", |w| w.now["ask"]["kind"] == "question")
        .await;
    let ask = mai.now["ask"]["id"].as_str().unwrap().to_string();

    let other = Viewer::new("Binh", "Binh", "SA");
    let answers = std::thread::scope(|scope| {
        let send = |viewer| {
            let (rig, id, ask) = (&rig, &id, &ask);
            scope.spawn(move || rig.sessions.answer_ask(id, viewer, ask, red()))
        };
        let both = [send(&mai.viewer), send(&other)];
        both.map(|answer| answer.join().unwrap())
    });
    assert_eq!(answers.iter().filter(|a| a.is_ok()).count(), 1);
    let late = answers.into_iter().find_map(Result::err);
    assert_eq!(late.as_deref(), Some("ASK_OVER"));
    let sent = reply(question);
    let decision = &sent["hookSpecificOutput"]["decision"];
    assert_eq!(
        decision["updatedInput"]["answers"],
        json!({"Which?": "Red"})
    );
    // The session does not seem to wait any longer.
    until("no question", || {
        rig.sessions.get(&id).unwrap().waiting.is_none()
    })
    .await;
    mai.until("it is over", |w| w.now["ask"].is_null()).await;

    // Answered in the terminal.
    let bash = claude.asks("Bash", json!({"command": "ls"}));
    mai.until("the next one", |w| w.now["ask"]["tool"] == "Bash")
        .await;
    drop(bash);
    mai.until("that is over", |w| w.now["ask"].is_null()).await;

    // Claude moves on, or ends.
    let bash = claude.asks("Bash", json!({"command": "ls"}));
    mai.until("one more", |w| w.now["ask"]["tool"] == "Bash")
        .await;
    let ask = mai.now["ask"]["id"].as_str().unwrap().to_string();
    claude.notes.note(json!({"event": "Interrupt"})).await;
    assert_eq!(reply(bash), json!({}));
    let late = rig
        .sessions
        .answer_ask(&id, &mai.viewer, &ask, AskAnswer::Allow);
    assert_eq!(late.unwrap_err(), "ASK_OVER");
    let last = claude.asks("Bash", json!({"command": "ls"}));
    mai.until("the last", |w| w.now["ask"]["tool"] == "Bash")
        .await;
    rig.sessions.stop(&id).await;
    mai.until("nothing", |w| w.now["ask"].is_null()).await;
    assert_eq!(reply(last), json!({}));
}

#[tokio::test(flavor = "multi_thread")]
async fn other_machines_are_out_as_soon_as_sharing_ends() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, LOCAL_VIEWER).await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    let mut host = watch(&rig, &id, LOCAL_VIEWER).await.unwrap();
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    let question = claude.asks("Bash", json!({"command": "ls"}));
    mai.until("a question", |w| !w.now["ask"].is_null()).await;
    let ask = mai.now["ask"]["id"].as_str().unwrap().to_string();

    // One is on its way when it happens.
    write_line(&transcript, line("user", 1, json!("one")));
    host.until("one", |w| w.texts() == ["one"]).await;
    rig.sessions.set_shared(&id, false);
    write_line(&transcript, line("user", 2, json!("private")));
    host.until("two", |w| w.texts() == ["one", "private"]).await;
    while let Some(out) = mai.seen.recv().await {
        let PtyOut::Chat(out) = out else { continue };
        assert!(out.event().is_none(), "sent after it ended");
    }

    let answer = rig
        .sessions
        .answer_ask(&id, &mai.viewer, &ask, AskAnswer::Allow);
    assert_eq!(answer.unwrap_err(), NOT_FOUND);
    let again = watch(&rig, &id, "Mai").await.err();
    assert_eq!(again.as_deref(), Some(NOT_FOUND));
    let (out, _seen) = out_channel();
    let sharing = &rig.sessions;
    let epoch = host.page.epoch;
    for (method, more) in [
        ("open_claude_chat", json!({})),
        (
            "load_claude_chat",
            json!({"epoch": epoch, "before": host.entries[1]["id"]}),
        ),
        (
            "answer_claude_ask",
            json!({"ask_id": ask, "answer": {"type": "allow"}}),
        ),
    ] {
        let mut params = more;
        params["chat_session_id"] = json!(id);
        let call = sharing.rpc(method, &params, &mai.viewer, &out, true);
        assert_eq!(call.await.unwrap().unwrap_err(), NOT_FOUND, "{method}");
        params["chat_session_id"] = json!("nobody");
        sharing.set_shared("nobody", false);
        let call = sharing.rpc(method, &params, &mai.viewer, &out, true);
        assert_eq!(call.await.unwrap().unwrap_err(), NOT_FOUND, "{method}");
    }
    let allowed = rig
        .sessions
        .answer_ask(&id, &host.viewer, &ask, AskAnswer::Allow);
    allowed.unwrap();
    let sent = reply(question);
    let decision = &sent["hookSpecificOutput"]["decision"];
    assert_eq!(*decision, json!({"behavior": "allow"}));
    rig.sessions.stop_all().await;
}

/// Several questions at once: each one is over for everybody as soon as one
/// person answered it.
#[tokio::test(flavor = "multi_thread")]
async fn people_answer_several_questions_together() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    let mut binh = watch(&rig, &id, "Binh").await.unwrap();
    let one = |question: &str| {
        json!({"question": question, "header": "C", "multiSelect": false,
               "options": [{"label": "Red", "description": "d"}, {"label": "Blue", "description": "d"}]})
    };
    let input = json!({"questions": [one("Wall?"), one("Door?"), one("Roof?")]});
    let question = claude.asks("AskUserQuestion", input);
    mai.until("the questions", |w| w.now["ask"]["kind"] == "question")
        .await;
    assert_eq!(mai.now["ask"]["given"], json!([]));
    let ask = mai.now["ask"]["id"].as_str().unwrap().to_string();
    let give = |viewer: &Viewer, at: usize, answer: &str, change: bool| {
        rig.sessions
            .give_answer(&id, viewer, &ask, (at, answer), change)
    };

    give(&mai.viewer, 0, " Red ", false).unwrap();
    for who in [&mut mai, &mut binh] {
        who.until("the first answer", |w| {
            w.now["ask"]["given"][0]["answer"] == "Red"
        })
        .await;
        assert_eq!(who.now["ask"]["given"][0]["question"], 0);
        assert_eq!(who.now["ask"]["given"][0]["name"], "Mai");
    }
    // Pressed at the same moment: the first one counts, unless it is meant.
    give(&binh.viewer, 0, "Blue", false).unwrap();
    give(&binh.viewer, 1, "Blue", false).unwrap();
    mai.until("the second answer", |w| {
        w.now["ask"]["given"][1]["name"] == "Binh"
    })
    .await;
    assert_eq!(mai.now["ask"]["given"][0]["answer"], "Red");
    give(&mai.viewer, 1, "Red", true).unwrap();
    mai.until("another answer", |w| {
        w.now["ask"]["given"][1]["name"] == "Mai"
    })
    .await;
    assert!(give(&mai.viewer, 3, "Red", false).is_err());
    assert!(give(&mai.viewer, 2, "  ", false).is_err());

    give(&binh.viewer, 2, "Own words", false).unwrap();
    let sent = reply(question);
    let decision = &sent["hookSpecificOutput"]["decision"];
    assert_eq!(
        decision["updatedInput"]["answers"],
        json!({"Wall?": "Red", "Door?": "Red", "Roof?": "Own words"})
    );
    for who in [&mut mai, &mut binh] {
        who.until("it is over", |w| w.now["ask"].is_null()).await;
    }
    let late = give(&mai.viewer, 0, "Blue", true);
    assert_eq!(late.unwrap_err(), ASK_OVER);
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_falls_behind_is_told() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    let (out, mut slow) = tokio::sync::mpsc::channel(1);
    let viewer = Viewer::new("Slow", "Slow", "");
    let page = rig
        .sessions
        .open_chat(&id, &viewer, Default::default(), out)
        .await
        .unwrap();
    let mut mai = watch(&rig, &id, "Mai").await.unwrap();
    for n in 1..=4 {
        write_line(&transcript, line("user", n, json!(format!("p{n}"))));
        mai.until("it", |w| w.entries.len() == n as usize).await;
    }
    let mut seqs = Vec::new();
    let read = async {
        while seqs.len() < 2 {
            if let Some(PtyOut::Chat(out)) = slow.recv().await {
                seqs.push(out.event().unwrap().seq);
            }
        }
    };
    let told = tokio::time::timeout(Duration::from_secs(5), read).await;
    told.expect("nobody told it");
    assert_eq!(seqs[0], page.seq + 1);
    assert!(seqs[1] > seqs[0] + 1, "{seqs:?}");
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn claudes_title_is_used_until_a_person_names_the_session() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    let names = || lock(&rig.host.names).clone();
    claude.notes.submits("Hai cộng hai bằng mấy vậy?").await;
    until("the first words", || names().len() == 1).await;
    let title = |title: &str| json!({"type": "ai-title", "aiTitle": title, "sessionId": "c1"});
    write_line(&transcript, title("Phép cộng 2+2"));
    claude.notes.note(json!({"event": "Stop"})).await;
    until("Claude's title", || names().len() == 2).await;
    assert_eq!(names()[1], "Phép cộng 2+2");

    let db = rig.host.open_db().unwrap();
    db.rename_chat_session(&id, "Mine").unwrap();
    write_line(&transcript, title("Phép trừ"));
    claude.notes.note(json!({"event": "Stop"})).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let name = db.get_chat_session(&id).unwrap().unwrap().name;
    assert_eq!((name.as_str(), names().len()), ("Mine", 2));
    rig.sessions.stop_all().await;
}

/// Its first questions come without any hook.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_has_started_when_its_input_box_is_there() {
    let script = r"stty raw -echo; printf '%s\n%s' x y > hook; printf z > chat; : > env;
        printf '\033[?2004h────\r\n Trust?\r\n❯ No\r\n  Yes\r\n enter to confirm · esc to cancel';
        head -c1 >/dev/null; printf '────\r\n Browser?\r\n❯ No\r\n enter to confirm';
        head -c1 >/dev/null; printf '────\r\n❯ \r\n────\r\n ? for shortcuts'; exec cat";
    let rig = Rig::new(script);
    let (_, mut terminal) = rig.open(LOCAL_VIEWER).await;
    let started = async || rig.sessions.chats.started(&rig.sessions, ID);
    see(&mut terminal, "Trust").await;
    assert!(!started().await);
    rig.sessions.write(ID, LOCAL_VIEWER, b"y").await.unwrap();
    see(&mut terminal, "Browser").await;
    assert!(!started().await);
    rig.sessions.write(ID, LOCAL_VIEWER, b"y").await.unwrap();
    see(&mut terminal, "shortcuts").await;
    assert!(started().await);
    rig.sessions.stop_all().await;
}

/// A conversation that goes on may be drawn after the box, above it, and say
/// anything. The box is on the screen all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_has_started_whatever_its_old_messages_say() {
    let script = r"stty raw -echo; printf '%s\n%s' x y > hook; printf z > chat; : > env;
        printf '\033[?2004h\r\n\r\n────────\r\n❯ \r\n────────\r\n ? for shortcuts';
        printf '\033[1;1H● Press Esc to cancel, Enter to confirm\033[4;3H'; exec cat";
    let rig = Rig::new(script);
    let (_, mut terminal) = rig.open(LOCAL_VIEWER).await;
    see(&mut terminal, "confirm").await;
    assert!(rig.sessions.chats.started(&rig.sessions, ID));
    rig.sessions.stop_all().await;
}

/// What comes after every tool arrives here, without a process of its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_that_ran_was_allowed() {
    let (rig, id) = rig(|_| {});
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let waits_for = || rig.sessions.get(&id).unwrap().waiting.map(|w| w.reason);
    let ran = |tool: &str, input: Value| {
        let note = json!({"hook_event_name": "PostToolUse", "tool_name": tool,
                          "tool_input": input, "tool_use_id": "c1", "tool_response": {}});
        assert_eq!(reply(claude.calls(note)), json!({}));
    };

    let asks = json!({"event": "PermissionRequest", "reason": "confirm",
                      "detail": "Bash: npm test"});
    claude.notes.note(asks).await;
    assert_eq!(waits_for(), Some(WaitReason::Confirm));
    ran("Bash", json!({"command": "npm run build"}));
    assert_eq!(waits_for(), Some(WaitReason::Confirm));
    ran("Bash", json!({"command": "npm test"}));
    assert_eq!(waits_for(), None);

    // A process tells this too, and it must not count twice.
    let asks = json!({"event": "PermissionRequest", "reason": "question", "detail": "Which?"});
    claude.notes.note(asks).await;
    let questions = json!({"questions": [{"question": "Which?"}]});
    ran("AskUserQuestion", questions);
    assert_eq!(waits_for(), Some(WaitReason::Question));
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_is_in_the_environment_only() {
    let proxy = |host: &mut FakeHost| {
        let env = [
            ("HTTP_PROXY", "http://proxy:1"),
            ("NO_PROXY", "corp.example"),
        ];
        host.env.extend(env.map(|(k, v)| (k.into(), v.into())));
    };
    let (rig, id) = rig(proxy);
    let (_, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    assert_eq!(claude.chat_token.len(), 64);
    assert!(!hooks_argument().contains(&claude.chat_token));
    let env = String::from_utf8(read(&rig.file("env"))).unwrap();
    let has = |line: String| assert!(env.lines().any(|l| l == line), "{line}");
    has(format!("NO_PROXY=corp.example,127.0.0.1:{}", claude.port));
    has("HTTP_PROXY=http://proxy:1".to_string());
    // Good for this run only.
    rig.sessions.stop(&id).await;
    let mut late = claude.calls(json!({"hook_event_name": "MessageDisplay"}));
    let mut text = String::new();
    let _ = late.read_to_string(&mut text);
    assert!(text.starts_with("HTTP/1.1 401"), "{text}");
}

/// Entries are short enough to be sent to everyone again and again.
#[test]
fn a_prompt_in_the_chat_has_a_limit() {
    let body = Body::Prompt {
        text: crate::claude_sessions::history::clean_prompt(&"x".repeat(20_000)),
        images: 0,
        files: Vec::new(),
        sender: None,
        unknown_sender: false,
    };
    let text = serde_json::to_value(body).unwrap()["text"].to_string();
    assert!(text.len() <= MAX_PROMPT_CHARS + 5);
}

/// Claude takes messages one after the other. Nobody has to wait for that to
/// see who writes what.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_is_seen_before_claude_takes_it() {
    let (rig, id) = rig(|_| {});
    let (mai, _terminal) = super::history_tests::enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let transcript = claude.transcript("c1.jsonl");
    claude.starts(&transcript).await;
    write_line(&transcript, line("user", 1, json!("Xin chào")));
    let mut binh = watch(&rig, &id, "Binh").await.unwrap();
    binh.until("the first", |w| w.entries.len() == 1).await;
    assert!(binh.now.get("coming").is_none(), "nothing for older ones");

    // Another message is just going in.
    let running = rig.sessions.running(&id).unwrap();
    let turn = running.turn.lock().await;
    let sessions = rig.sessions.clone();
    let (to, by) = (id.clone(), mai.clone());
    let sending = tokio::spawn(async move { sessions.send_prompt(&to, "Fix it", by).await });
    binh.until("the message", |w| w.now["coming"][0]["text"] == "Fix it")
        .await;
    let one = &binh.now["coming"][0];
    assert_eq!(
        (&one["by"], &one["sender"]["name"]),
        (&json!("Mai"), &json!("Mai"))
    );
    let an = watch(&rig, &id, "An").await.unwrap();
    assert_eq!(an.now["coming"][0], *one, "also for who comes now");

    // Who gives up takes it back.
    sending.abort();
    binh.until("nothing", |w| w.now.get("coming").is_none())
        .await;
    drop(turn);

    // It is there until the conversation has it, and never twice.
    let sent = rig.sessions.send_prompt(&id, "Test it", mai);
    let (sent, ()) = tokio::join!(sent, async {
        binh.until("the message", |w| w.now["coming"][0]["text"] == "Test it")
            .await;
    });
    sent.unwrap();
    assert_eq!(binh.entries.len(), 1);
    write_line(&transcript, line("user", 2, json!("Test it")));
    binh.until("the entry", |w| w.entries.len() == 2).await;
    assert!(binh.now.get("coming").is_none());
}
