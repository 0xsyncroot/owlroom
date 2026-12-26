//! Sessions that nobody uses give their process back, and go on later. With a
//! stand-in for Claude that draws an empty input box.

use super::chat_tests::{Claude, line, reply, rig_with_args, write_line};
use super::*;
use serde_json::{Value, json};

const BOX: &str = "printf '\\033[?2004h────────\\r\\n❯ \\r\\n────────'; ";

struct Room {
    rig: Rig,
    id: String,
    claude: Claude,
    transcript: PathBuf,
}

/// Where the stand-in for `id` takes messages, and what it is called.
fn is_there(rig: &Rig, id: &str, name: &str, address: &str) {
    let pid = rig.sessions.running(id).unwrap().pty.pid.unwrap();
    let dir = rig.file("config/sessions");
    std::fs::create_dir_all(&dir).unwrap();
    let row = json!({"name": name, "messagingSocketPath": address,
                     "sessionId": rig.sessions.chats.claude_of(id).and_then(|(_, id)| id)});
    std::fs::write(dir.join(format!("{pid}.json")), row.to_string()).unwrap();
}

impl Room {
    /// One that did a turn and has nothing to do.
    async fn new(script: &str) -> Self {
        Self::with_args(script, &[]).await
    }

    async fn with_args(script: &str, args: &[&str]) -> Self {
        let (rig, id) = rig_with_args(&format!("{BOX}{script} exec cat"), args);
        let (mai, _) = super::history_tests::enter(&rig, &id, "Mai").await;
        let claude = Claude::of(&rig).await;
        let transcript = claude.transcript("room.jsonl");
        write_line(&transcript, line("user", 1, json!("Go")));
        claude.starts(&transcript).await;
        claude
            .note(json!({"event": "UserPromptSubmit", "prompt": "Go"}))
            .await;
        claude.note(json!({"event": "Stop"})).await;
        is_there(&rig, &id, "beta", "/run/old.sock");
        let room = Self {
            rig,
            id,
            claude,
            transcript,
        };
        until("the box", || {
            let shown = room.rig.sessions.hub.input_box(&room.id);
            shown.is_some_and(|shown| shown.is_empty())
        })
        .await;
        until("the prompt", || room.live().last_prompt.is_some()).await;
        room.rig.sessions.leave(&room.id, &mai.id);
        room
    }

    fn live(&self) -> LiveSession {
        self.rig.sessions.get(&self.id).unwrap()
    }

    fn runs(&self) -> bool {
        self.rig.sessions.running(&self.id).is_some()
    }

    /// Whether it rests once nobody has used it for a while.
    async fn rests(&self) -> bool {
        self.rig.sessions.rest_unused(Duration::ZERO).await;
        assert_eq!(self.runs(), !self.live().resting);
        self.live().resting
    }

    fn uses(&self, tool: &str) {
        let block = json!({"type": "tool_use", "id": "t1", "name": tool, "input": {}});
        write_line(&self.transcript, line("assistant", 2, json!([block])));
        let block = json!({"type": "tool_result", "tool_use_id": "t1", "content": "ok"});
        write_line(&self.transcript, line("user", 3, json!([block])));
    }

    /// The next process writes how to reach it anew.
    fn forgets(&self) {
        for file in ["chat", "hook", "env"] {
            std::fs::remove_file(self.rig.file(file)).unwrap();
        }
    }

    fn starts(&self) -> u64 {
        self.rig.host.starts.load(Ordering::SeqCst)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_nobody_uses_rests_and_goes_on_later() {
    let room = Room::new("").await;
    let before = room.live();
    let pid = room
        .rig
        .sessions
        .running(&room.id)
        .unwrap()
        .pty
        .pid
        .unwrap();
    assert!(room.rests().await);
    assert!(crate::process_tree::start_time_ms(pid).is_none());

    // It is still there for everyone, as it was.
    let live = room.live();
    assert_eq!(live.state, ActivityState::Idle);
    assert_eq!(live.waiting, before.waiting);
    assert_eq!(live.last_prompt, before.last_prompt);
    // Claude Code would keep a name that it is started with.
    assert_eq!(live.claude_name, None);
    assert_eq!(room.rig.sessions.list(), [live]);
    let changes = lock(&room.rig.host.changes).clone();
    assert!(changes.iter().all(|one| one.state != ActivityState::Exited));
    assert!(changes.last().unwrap().resting);

    let (_mai, _seen) = super::history_tests::enter(&room.rig, &room.id, "Mai").await;
    assert!(room.runs() && !room.live().resting);
    assert_eq!(room.starts(), 2);
}

/// While it rests nothing runs, so the way to sign in that is chosen now counts.
/// The next process says by itself how it signs in.
#[tokio::test(flavor = "multi_thread")]
async fn one_on_the_saved_key_is_on_it_again_after_a_rest() {
    use crate::claude_sign_in::{SignIn, helper};
    let key = format!(
        r#"{{"apiKeyHelper":"owlroom {} 0a1b k.json"}}"#,
        helper::FLAG
    );
    for (args, is_on_key) in [(vec!["--settings", &key], true), (vec![], false)] {
        let room = Room::with_args("", &args).await;
        let sessions = &room.rig.sessions;
        assert_eq!(sessions.hub.runs_without_key(&room.id), !is_on_key);
        assert!(room.rests().await);
        assert!(!sessions.hub.runs_without_key(&room.id));
        let asks = || sessions.signs_in_with(&room.id, SignIn::default());
        assert!(asks().is_some());

        let (_mai, _seen) = super::history_tests::enter(&room.rig, &room.id, "Mai").await;
        assert_eq!((room.runs(), room.starts()), (true, 2));
        assert_eq!(sessions.hub.runs_without_key(&room.id), !is_on_key);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_starts_it_again() {
    let room = Room::new("").await;
    assert!(room.rests().await);
    let mai = Viewer::new("Mai", "Mai", "BA");
    room.rig.sessions.set_shared(&room.id, true);
    let sent = room.rig.sessions.send_prompt(&room.id, "Go on", mai);
    sent.await.unwrap();
    assert!(room.runs());
    assert_eq!(
        room.rig
            .host
            .prompts
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .as_deref(),
        Some("Go on")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_is_needed_or_used_runs_on() {
    let room = Room::new("").await;
    let sessions = &room.rig.sessions;

    // Somebody looks at it, or at its chat.
    let (mai, _seen) = super::history_tests::enter(&room.rig, &room.id, "Mai").await;
    assert!(!room.rests().await);
    let (out, _chat) = out_channel();
    sessions
        .open_chat(&room.id, &mai, Default::default(), out)
        .await
        .unwrap();
    sessions.hub.leave(&room.id, &mai.id, Moment::now());
    assert!(!room.rests().await);
    sessions.viewer_left(&mai.id);

    // It works.
    room.claude
        .note(json!({"event": "UserPromptSubmit", "prompt": "x"}))
        .await;
    assert!(!room.rests().await);
    room.claude.note(json!({"event": "Stop"})).await;

    // Not long enough.
    sessions.rest_unused(Duration::from_secs(60)).await;
    assert!(room.runs());

    // Something else would be lost.
    room.uses("CronCreate");
    assert!(!room.rests().await);
    assert_eq!(room.starts(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_person_allowed_for_this_session_keeps_it() {
    let room = Room::new("").await;
    drop(room.claude.asks("Bash", json!({"command": "make"})));
    let running = room.rig.sessions.running(&room.id).unwrap();
    until("the ask", || !running.signs.may_rest()).await;
    room.claude.note(json!({"event": "Stop"})).await;
    assert!(!room.rests().await);
}

/// Such as a development server.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_a_command_left_keeps_it() {
    let room = Room::new("").await;
    room.uses("Bash");
    assert!(room.rests().await);

    let room =
        Room::new("(while [ ! -e go ]; do sleep 0.02; done; sleep 30 & echo $! > left; wait) &")
            .await;
    room.uses("Read");
    std::fs::write(room.rig.file("go"), "").unwrap();
    until("the program", || !read(&room.rig.file("left")).is_empty()).await;
    room.uses("Bash");
    assert!(!room.rests().await);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_session_finds_and_wakes_it() {
    let room = Room::new("").await;
    let (rig, sessions) = (&room.rig, room.rig.sessions.clone());
    assert!(room.rests().await);
    room.forgets();
    let host = sessions.host().unwrap();
    let other = host
        .open_db()
        .unwrap()
        .create_chat_session("w1")
        .unwrap()
        .id;
    let (_mai, _seen) = super::history_tests::enter(rig, &other, "Mai").await;
    let claude = Claude::of(rig).await;
    claude.starts(&claude.transcript("other.jsonl")).await;

    let listed = json!({"hook_event_name": "PostToolUse", "tool_name": "ListAgents",
                        "tool_input": {}, "tool_response": "none"});
    let told = reply(claude.calls(listed.clone()));
    let told = told["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(told.contains("\"beta\""), "{told}");

    let writes = |to: &str| {
        claude.calls(
            json!({"hook_event_name": "PreToolUse", "tool_name": "SendMessage",
                            "tool_input": {"to": to, "message": "Hello"}}),
        )
    };
    // Not one of ours, nor when another one has the name now.
    assert_eq!(reply(writes("somebody")), json!({}));
    is_there(rig, &other, "beta", "/run/other.sock");
    assert_eq!(reply(writes("beta")), json!({}));
    is_there(rig, &other, "delta", "/run/other.sock");
    assert!(!room.runs());

    // Nobody is signed in any more: Claude hears why, and the message stays.
    let signed_out = &rig.host.signed_out;
    signed_out.store(true, Ordering::SeqCst);
    let refused = &reply(writes("uds:/run/old.sock"))["hookSpecificOutput"];
    assert_eq!(refused["permissionDecision"], "deny");
    let why = refused["permissionDecisionReason"].as_str().unwrap();
    assert!(why.ends_with(SIGNED_OUT), "{why}");
    assert!(!room.runs() && room.live().resting);
    signed_out.store(false, Ordering::SeqCst);

    // It answers once the other can take the message, by its old address too.
    room.forgets();
    let answer = writes("uds:/run/old.sock");
    until("its start", || room.runs()).await;
    until("its hooks", || {
        rig.file("hook").exists() && rig.file("chat").exists()
    })
    .await;
    let again = Claude::of(rig).await;
    again.starts(&room.transcript).await;
    is_there(rig, &room.id, "gamma", "/run/new.sock");
    let answer = reply(answer);
    let input = &answer["hookSpecificOutput"]["updatedInput"];
    assert_eq!(
        *input,
        json!({"to": "uds:/run/new.sock", "message": "Hello"})
    );
    // By the name that it had, and by the one it has. It starts only once.
    let answer = reply(writes("beta"));
    let input = &answer["hookSpecificOutput"]["updatedInput"];
    assert_eq!(*input, json!({"to": "gamma", "message": "Hello"}));
    assert_eq!(reply(writes("gamma")), json!({}));
    assert_eq!(
        reply(claude.calls(listed)),
        Value::Object(Default::default())
    );
    assert_eq!(room.starts(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_rests_can_be_ended() {
    let room = Room::new("").await;
    assert!(room.rests().await);
    room.rig.sessions.stop(&room.id).await;
    assert!(room.rig.sessions.get(&room.id).is_none());
    let last = lock(&room.rig.host.changes).last().cloned().unwrap();
    assert_eq!((last.state, last.resting), (ActivityState::Exited, false));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_one_that_codex_has_says_why_it_stays() {
    let room = Room::new("").await;
    let (rig, sessions) = (&room.rig, room.rig.sessions.clone());
    room.claude.note(json!({"event": "Stop"})).await;
    let codex = SessionAgent::Codex;
    sessions.switch_agent(&room.id, codex, false).await.unwrap();
    assert!(!room.runs());
    room.forgets();
    let db = sessions.host().unwrap().open_db().unwrap();
    let other = db.create_chat_session("w1").unwrap().id;
    let (_mai, _seen) = super::history_tests::enter(rig, &other, "Mai").await;
    let claude = Claude::of(rig).await;
    claude.starts(&claude.transcript("other.jsonl")).await;
    let said = |to: &str| {
        let input = json!({"to": to, "message": "Hello"});
        let call = json!({"hook_event_name": "PreToolUse", "tool_name": "SendMessage",
                          "tool_input": input});
        reply(claude.calls(call))["hookSpecificOutput"].clone()
    };
    for to in ["beta", "uds:/run/old.sock"] {
        let said = said(to);
        assert_eq!(said["permissionDecision"], "deny", "{to}");
        let why = said["permissionDecisionReason"].as_str().unwrap();
        assert!(why.starts_with("Codex works in the other session"), "{why}");
    }
    // Nobody started it for that.
    assert!(!room.runs());
}
