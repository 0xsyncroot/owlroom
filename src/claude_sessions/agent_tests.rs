//! A session that goes from Claude to another agent and back, with scripts as
//! all of them.

use super::chat_tests::{Claude, line, rig_of, write_line};
use super::*;
use crate::agent::naming::claude_transcript_path_in;
use crate::claude_sessions::agents::switch::{BUSY, SessionAgents};
use crate::claude_sessions::agents::{OtherRun, Seat, SessionAgent};
use crate::claude_sessions::chat::{Body, ChatPage, Limit, NoteKind, Opening};
use crate::claude_sessions::offers::ModelChoice;
use crate::claude_sessions::{SessionStart, WaitReason};
use serde_json::{Value, json};

use SessionAgent::{Antigravity, Codex};

const BOX: &str = "printf '\\033[?2004h────────\\r\\n❯ \\r\\n────────'; exec cat";

/// What the host adds to the command when another agent has the session.
pub(super) fn other_run(host: &FakeHost, id: &str) -> Option<Box<OtherRun>> {
    let db = host.open_db().ok()?;
    let agent = SessionAgent::of(&db, id).unwrap();
    if agent.is_claude() {
        return None;
    }
    let start = SessionStart {
        session_id: db.get_chat_session(id).unwrap().unwrap().session_id?,
        resume: true,
        fork_of: None,
    };
    let config = host.dir.join("config");
    let seat = Seat::of(&db, id, agent, &start, &host.dir, config).unwrap();
    Some(Box::new(seat.take(&db, id, 1).unwrap()))
}

struct Room {
    rig: Rig,
    id: String,
    me: Viewer,
    claude: Claude,
    transcript: PathBuf,
    _seen: Receiver<PtyOut>,
}

impl Room {
    /// Claude has said a word and waits.
    async fn new() -> Self {
        let (rig, id) = rig_of(BOX);
        let (me, seen) = super::history_tests::enter(&rig, &id, "Mai").await;
        let claude = Claude::of(&rig).await;
        let transcript = claude_transcript_path_in(
            &rig.file("config"),
            &rig.host.dir.to_string_lossy(),
            "11111111-1111-4111-8111-111111111111",
        );
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        write_line(&transcript, line("user", 1, json!("Remember HERON")));
        claude.starts(&transcript).await;
        let prompt = json!({"event": "UserPromptSubmit", "prompt": "Remember HERON"});
        claude.note(prompt).await;
        let said = json!([{"type": "text", "text": "Claude knows it"}]);
        write_line(&transcript, line("assistant", 2, said));
        Self {
            rig,
            id,
            me,
            claude,
            transcript,
            _seen: seen,
        }
    }

    async fn stops(&self) {
        self.claude.note(json!({"event": "Stop"})).await;
    }

    async fn page(&self) -> ChatPage {
        let opening = Opening {
            name: None,
            limit: None,
            only_added: false,
        };
        let (out, _) = out_channel();
        let sessions = &self.rig.sessions;
        let page = sessions.open_chat(&self.id, &self.me, opening, out).await;
        page.unwrap()
    }

    /// What the chat shows, in short.
    async fn shown(&self) -> Vec<String> {
        let short = |body: Body| match body {
            Body::Prompt { text, .. } => Some(format!("> {text}")),
            Body::Text { text } => Some(text),
            Body::Note {
                note: NoteKind::Agent,
                text,
                ..
            } => Some(format!("-- {text}")),
            _ => None,
        };
        let entries = self.page().await.entries;
        entries.into_iter().filter_map(|e| short(e.body)).collect()
    }

    async fn shows(&self, wanted: &[&str]) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let shown = self.shown().await;
            if shown == wanted {
                return;
            }
            assert!(Instant::now() < deadline, "{shown:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// What the menus of an older app on a paired machine would type.
    async fn takes_no_command_of_claude(&self) {
        for command in ["/model opus", "/rewind", "/context all", "/plugin"] {
            let sent = self
                .rig
                .sessions
                .send_prompt(&self.id, command, self.me.clone());
            let why = sent.await.unwrap_err();
            assert!(why.starts_with("Codex does not know"), "{command}: {why}");
        }
    }

    async fn switch(&self, to: SessionAgent, stop_work: bool) -> Result<(), String> {
        let sessions = &self.rig.sessions;
        sessions.switch_agent(&self.id, to, stop_work).await
    }

    fn holder(&self) -> SessionAgent {
        SessionAgent::of(&self.rig.host.open_db().unwrap(), &self.id).unwrap()
    }

    fn runs(&self) -> bool {
        self.rig.sessions.running(&self.id).is_some()
    }

    async fn opens(&self) -> Receiver<PtyOut> {
        let (out, seen) = out_channel();
        let sessions = &self.rig.sessions;
        let me = self.me.clone();
        sessions.open(&self.id, me, 100, 30, out).await.unwrap();
        seen
    }

    fn live(&self) -> LiveSession {
        self.rig.sessions.get(&self.id).unwrap()
    }

    /// The conversation file of the session.
    fn record(&self) -> PathBuf {
        let db = self.rig.host.open_db().unwrap();
        let session = db.get_chat_session(&self.id).unwrap().unwrap();
        let name = format!("{}.jsonl", session.session_id.unwrap());
        self.transcript.with_file_name(name)
    }

    /// Codex begins its own file and adds what it says.
    fn codex_writes(&self, rows: &[Value]) {
        let record = self.record();
        let told = format!("read {}/handover.md", record.with_extension("").display());
        self.a_codex_writes("c0de", &told, rows);
    }

    /// What it says to its API and hears from it, after the first words.
    fn codex_answers(&self, rows: &[Value]) {
        let day = chrono::Local::now().format("%Y/%m/%d").to_string();
        let path = self.rig.file("codex/sessions").join(day);
        let now = chrono::Utc::now().to_rfc3339();
        for row in rows {
            let row = json!({"timestamp": now, "type": "response_item", "payload": row});
            write_line(&path.join("rollout-c0de.jsonl"), row);
        }
    }

    /// Any Codex in the folder of the session, that was told this.
    fn a_codex_writes(&self, id: &str, told: &str, rows: &[Value]) {
        let day = chrono::Local::now().format("%Y/%m/%d").to_string();
        let dir = self.rig.file("codex/sessions").join(day);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-{id}.jsonl"));
        let now = chrono::Utc::now().to_rfc3339();
        if !path.exists() {
            let about = json!({"id": id, "timestamp": now, "cwd": self.rig.host.dir});
            let content = json!([{"type": "input_text", "text": told}]);
            let told = json!({"type": "message", "role": "developer", "content": content});
            for (kind, payload) in [("session_meta", about), ("response_item", told)] {
                write_line(
                    &path,
                    json!({"timestamp": now, "type": kind, "payload": payload}),
                );
            }
        }
        for row in rows {
            write_line(
                &path,
                json!({"timestamp": now, "type": "event_msg", "payload": row}),
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn codex_goes_on_and_claude_reads_what_it_did() {
    let room = Room::new().await;
    room.stops().await;
    let before = std::fs::read_to_string(&room.transcript).unwrap();
    room.switch(Codex, false).await.unwrap();
    assert_eq!((room.holder(), room.runs()), (Codex, false));
    room.takes_no_command_of_claude().await;
    assert!(!room.runs());

    let _seen = room.opens().await;
    assert_eq!(room.live().agent, Codex);
    room.takes_no_command_of_claude().await;
    // A second click on the same.
    let pty_id = room.live().pty_id;
    room.switch(Codex, true).await.unwrap();
    assert_eq!(room.live().pty_id, pty_id);

    // The person's own Codex, in a terminal of theirs in the same folder.
    let theirs = json!({"type": "user_message", "message": "Between us"});
    room.a_codex_writes("theirs", "be kind", &[theirs]);
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(room.live().state, ActivityState::Idle);
    room.codex_writes(&[
        json!({"type": "task_started"}),
        json!({"type": "user_message", "message": "Which word?"}),
    ]);
    until("its work", || room.live().state == ActivityState::Running).await;
    room.codex_writes(&[
        json!({"type": "agent_message", "message": "HERON"}),
        json!({"type": "task_complete", "last_agent_message": "HERON", "duration_ms": 5}),
    ]);
    let is_done = |live: LiveSession| {
        live.state == ActivityState::Idle
            && live.waiting.is_some_and(|w| w.reason == WaitReason::Done)
    };
    until("its end", || is_done(room.live())).await;
    let words = [
        "> Remember HERON",
        "Claude knows it",
        "-- codex",
        "> Which word?",
        "HERON",
    ];
    room.shows(&words).await;

    // What it said last is in the file even when it is ended at once.
    room.codex_writes(&[
        json!({"type": "user_message", "message": "And then?"}),
        json!({"type": "agent_message", "message": "Nothing"}),
    ]);
    until("its work", || room.live().state == ActivityState::Running).await;
    let busy = room.switch(SessionAgent::Claude, false).await;
    assert_eq!(busy, Err(format!("{BUSY}:working")));
    room.switch(SessionAgent::Claude, true).await.unwrap();
    assert!(room.holder().is_claude());
    // Claude's own file stays as it was.
    assert_eq!(std::fs::read_to_string(&room.transcript).unwrap(), before);
    assert_ne!(room.record(), room.transcript);
    let record = std::fs::read_to_string(room.record()).unwrap();
    assert!(!record.contains("Between us"));
    for said in ["Claude knows it", "Which word?", "And then?", "Nothing"] {
        assert_eq!(record.matches(said).count(), 1, "{said}");
    }
}

/// A model of Codex is a flag of its next start. What it says about the old
/// one at its end must not count, and what a person changes in its terminal
/// must.
#[tokio::test(flavor = "multi_thread")]
async fn codex_goes_on_with_the_model_that_was_chosen_last() {
    let room = Room::new().await;
    let sessions = &room.rig.sessions;
    let chosen = || {
        let known = room.rig.host.open_db().unwrap().session_agents(&room.id);
        let codex = known.unwrap().into_iter().find(|row| row.agent == "codex");
        codex.map(|row| (row.model, row.effort)).unwrap_or_default()
    };
    let change = async |agent, model: &str, effort: Option<&str>| {
        let choice = ModelChoice {
            model: Some(model.into()),
            effort: effort.map(str::to_string),
        };
        sessions.change_model(&room.id, agent, choice).await
    };
    // Claude has it, and changes its model by a command.
    assert!(change(Codex, "luna", None).await.is_err());
    assert!(change(SessionAgent::Claude, "opus", None).await.is_err());
    room.stops().await;
    room.switch(Codex, false).await.unwrap();
    let _seen = room.opens().await;
    let settings = |model: &str| {
        json!({"type": "thread_settings_applied",
        "thread_settings": {"model": model, "reasoning_effort": "low"}})
    };
    room.codex_writes(&[
        settings("astra"),
        json!({"type": "user_message", "message": "Which word?"}),
    ]);
    until("its work", || room.live().state == ActivityState::Running).await;
    let busy = change(Codex, "luna", Some("high")).await;
    assert_eq!(busy, Err(format!("{BUSY}:working")));
    assert_eq!(chosen(), (None, None));
    room.codex_writes(&[json!({"type": "task_complete", "duration_ms": 5})]);
    until("its end", || room.live().state == ActivityState::Idle).await;

    room.codex_writes(&[settings("astra")]);
    change(Codex, "luna", Some("high")).await.unwrap();
    assert!(!room.runs());
    assert_eq!(chosen(), (Some("luna".into()), Some("high".into())));
    let _seen = room.opens().await;
    room.codex_writes(&[settings("sol")]);
    let sol = (Some("sol".into()), Some("low".into()));
    until("the change in its terminal", || chosen() == sol).await;
}

/// Codex hears it from its own hook, before it writes the message down.
#[tokio::test(flavor = "multi_thread")]
async fn codex_hears_who_sent_a_message_and_claude_reads_it_later() {
    let room = Room::new().await;
    let sessions = &room.rig.sessions;
    sessions.set_shared(&room.id, true);
    room.stops().await;
    room.switch(Codex, false).await.unwrap();
    std::fs::remove_file(room.rig.file("hook")).unwrap();
    let _seen = room.opens().await;
    let codex = super::history_tests::Claude::of(&room.rig).await;
    let sends = async |text: &str| {
        let mut keys = text.as_bytes().to_vec();
        keys.push(b'\r');
        let typed = sessions.write(&room.id, &room.me.id, &keys).await;
        typed.unwrap();
        let hook = json!({"event": "UserPromptSubmit", "prompt": text});
        let said = codex.asks(hook).await;
        room.codex_writes(&[json!({"type": "user_message", "message": text})]);
        until("its work", || room.live().state == ActivityState::Running).await;
        room.codex_writes(&[
            json!({"type": "agent_message", "message": format!("Did {text}")}),
            json!({"type": "task_complete", "duration_ms": 5}),
        ]);
        until("its end", || room.live().state == ActivityState::Idle).await;
        said
    };
    let said = sends("Use Postgres").await.unwrap();
    let said = &said["hookSpecificOutput"];
    assert_eq!(said["hookEventName"], "UserPromptSubmit");
    let note = said["additionalContext"].as_str().unwrap();
    let mais = "Owlroom: the message \"Use Postgres\" was sent by Mai (BA) from another computer";
    assert!(note.starts_with(mais), "{note}");
    // The history still has the sender, although the hook asked first.
    let last = || room.live().last_prompt;
    until("the history", || {
        last().is_some_and(|p| p.preview == "Use Postgres")
    })
    .await;
    assert_eq!(last().unwrap().name, "Mai");

    // The chat shows the words alone, and Claude finds the note behind them.
    let shown = room.shown().await;
    assert!(shown.contains(&"> Use Postgres".to_string()), "{shown:?}");
    assert!(!shown.iter().any(|line| line.contains("Owlroom")));
    let rows = || {
        let record = std::fs::read_to_string(room.record()).unwrap();
        let rows = record.lines().map(|row| serde_json::from_str(row).unwrap());
        rows.collect::<Vec<Value>>()
    };
    let rows = rows();
    let at = rows
        .iter()
        .position(|row| row["message"]["content"] == "Use Postgres")
        .unwrap();
    let after = &rows[at + 1];
    assert_eq!(after["parentUuid"], rows[at]["uuid"]);
    assert_eq!(after["attachment"]["type"], "hook_additional_context");
    assert_eq!(after["attachment"]["content"], json!([note]));
    assert_eq!(rows[at + 2]["parentUuid"], after["uuid"]);
    sessions.stop_all().await;
}

/// One step of Antigravity, as it writes it.
fn step(n: u32, source: &str, kind: &str, more: Value) -> Value {
    let mut row = json!({"step_index": n, "source": source, "type": kind, "status": "DONE",
        "created_at": "2026-12-26T08:00:00Z"});
    for (key, value) in more.as_object().unwrap() {
        row[key] = value.clone();
    }
    row
}

#[tokio::test(flavor = "multi_thread")]
async fn antigravity_is_told_and_its_hooks_end_the_turns() {
    let room = Room::new().await;
    room.stops().await;
    room.switch(Antigravity, false).await.unwrap();
    std::fs::remove_file(room.rig.file("hook")).unwrap();
    let _seen = room.opens().await;
    let agy = super::history_tests::Claude::of(&room.rig).await;
    let begins = |name: &str| {
        let path = room.rig.file(&format!("{name}.jsonl"));
        let event = json!({"event": "SessionStart", "claude_session_id": name,
            "transcript_path": path});
        (event, path)
    };
    // It hears once what was said before.
    let (event, path) = begins("first");
    let told = agy.asks(event.clone()).await.unwrap().to_string();
    assert!(told.contains("Claude knows it"), "{told}");
    assert_eq!(agy.asks(event).await, None);

    let asks = |n: u32, text: &str| {
        let content = format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>");
        step(
            n,
            "USER_EXPLICIT",
            "USER_INPUT",
            json!({"content": content}),
        )
    };
    let runs = |n: u32, text: &str| {
        let calls = json!([{"name": "run_command", "args": {"CommandLine": "ls"}}]);
        let more = json!({"content": text, "tool_calls": calls});
        [
            step(n, "MODEL", "PLANNER_RESPONSE", more),
            step(n + 1, "MODEL", "RUN_COMMAND", json!({"content": "a file"})),
        ]
    };
    write_line(&path, asks(0, "One?"));
    until("its work", || room.live().state == ActivityState::Running).await;
    for row in runs(1, "First") {
        write_line(&path, row);
    }
    // The next message was waiting, and it goes on with that at once.
    agy.note(json!({"event": "Stop"})).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    write_line(&path, asks(3, "Two?"));
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(room.live().state, ActivityState::Running);

    // A new conversation counts its steps from the start again.
    let (event, path) = begins("second");
    agy.note(event).await;
    write_line(&path, asks(0, "Three?"));
    for row in runs(1, "Third") {
        write_line(&path, row);
    }
    room.shows(&[
        "> Remember HERON",
        "Claude knows it",
        "-- antigravity",
        "> One?",
        "First",
        "> Two?",
        "> Three?",
        "Third",
    ])
    .await;
    agy.note(json!({"event": "Stop"})).await;
    until("its end", || room.live().state == ActivityState::Idle).await;

    // Back in the first one, only what is new there.
    let (event, path) = begins("first");
    agy.note(event).await;
    write_line(&path, asks(4, "Four?"));
    until("its work", || room.live().state == ActivityState::Running).await;
    let shown = room.shown().await;
    assert_eq!(shown.iter().filter(|text| *text == "> One?").count(), 1);
    assert_eq!(shown.last().unwrap(), "> Four?");

    let record = std::fs::read_to_string(room.record()).unwrap();
    let rows = record.lines().map(|l| serde_json::from_str(l).unwrap());
    let blocks: Vec<Value> = rows
        .filter_map(|row: Value| row["message"]["content"].as_array()?.first().cloned())
        .collect();
    let ids = |key: &str| {
        let ids = blocks
            .iter()
            .filter_map(|b| b[key].as_str().map(str::to_string));
        ids.collect::<Vec<_>>()
    };
    let (calls, answers) = (ids("id"), ids("tool_use_id"));
    assert_eq!((calls.len(), &calls), (2, &answers));
    assert_ne!(calls[0], calls[1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_lost_when_the_file_can_not_be_written_for_a_while() {
    let room = Room::new().await;
    room.stops().await;
    room.switch(Codex, false).await.unwrap();
    std::fs::remove_file(room.rig.file("hook")).unwrap();
    let _seen = room.opens().await;
    let codex = super::history_tests::Claude::of(&room.rig).await;
    let call = json!({"type": "function_call", "name": "shell", "call_id": "c1",
                      "arguments": "{\"command\":\"ls\"}"});
    let answer = json!({"type": "function_call_output", "call_id": "c1", "output": "a file"});
    room.codex_writes(&[json!({"type": "user_message", "message": "Look"})]);
    room.codex_answers(&[call]);
    room.codex_writes(&[json!({"type": "agent_message", "message": "While it runs"})]);
    let record = || std::fs::read_to_string(room.record()).unwrap_or_default();
    until("the call", || record().contains("tool_use")).await;

    let away = room.record().with_extension("away");
    std::fs::rename(room.record(), &away).unwrap();
    std::fs::create_dir(room.record()).unwrap();
    room.codex_answers(&[answer]);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    std::fs::remove_dir(room.record()).unwrap();
    std::fs::rename(&away, room.record()).unwrap();
    until("the rest", || record().contains("While it runs")).await;
    for said in ["a file", "While it runs", "tool_result"] {
        assert_eq!(record().matches(said).count(), 1, "{said}");
    }

    // The person begins another conversation right after the end of a turn.
    room.codex_writes(&[json!({"type": "task_complete", "duration_ms": 5})]);
    let next = room.rig.file("next.jsonl");
    let event = json!({"event": "SessionStart", "claude_session_id": "next",
                       "transcript_path": next});
    codex.note(event).await;
    until("its end", || room.live().state == ActivityState::Idle).await;
}

/// The figures are Claude's, and the others work on a copy of what it said.
#[tokio::test(flavor = "multi_thread")]
async fn the_work_of_another_agent_is_not_counted_as_claudes() {
    let room = Room::new().await;
    let mut said = line("assistant", 3, json!([{"type": "text", "text": "Yes"}]));
    said["message"]["model"] = json!("claude-opus-5-6");
    said["message"]["usage"] = json!({"input_tokens": 10, "output_tokens": 5});
    write_line(&room.transcript, said);
    let own = "11111111-1111-4111-8111-111111111111";
    for mut note in [
        json!({"event": "UserPromptSubmit", "prompt": "And?"}),
        json!({"event": "Stop"}),
    ] {
        note["claude_session_id"] = json!(own);
        room.claude.note(note).await;
    }
    let sum = |what: &str| {
        let db = room.rig.host.open_db().unwrap();
        let sum = format!("SELECT COALESCE(SUM({what}), 0) FROM agent_sessions");
        db.conn().query_row(&sum, [], |row| row.get::<_, i64>(0))
    };
    until("Claude's turn", || sum("turn_count") == Ok(1)).await;
    room.switch(Codex, false).await.unwrap();
    let _seen = room.opens().await;
    room.codex_writes(&[json!({"type": "user_message", "message": "Which word?"})]);
    until("its work", || room.live().state == ActivityState::Running).await;
    room.switch(SessionAgent::Claude, true).await.unwrap();
    until("all is counted", || !room.rig.sessions.usage.is_working()).await;
    assert_eq!((sum("turn_count"), sum("1")), (Ok(1), Ok(1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_asks_before_it_ends_the_work_of_claude() {
    let room = Room::new().await;
    until("its work", || room.live().state == ActivityState::Running).await;
    let busy = |what: &str| Err(format!("{BUSY}:{what}"));
    assert_eq!(room.switch(Codex, false).await, busy("working"));

    let input = json!({"questions": [{"question": "Which?", "header": "H", "multiSelect": false,
                       "options": [{"label": "A", "description": ""}]}]});
    let asked = room.claude.asks("AskUserQuestion", input);
    let note = json!({"event": "Notification", "reason": "question"});
    room.claude.note(note).await;
    until("its question", || {
        room.live().waiting.is_some_and(|w| w.reason.needs_answer())
    })
    .await;
    assert_eq!(room.switch(Codex, false).await, busy("asking"));
    assert!(room.runs() && room.holder().is_claude());

    room.switch(Codex, true).await.unwrap();
    assert_eq!((room.holder(), room.runs()), (Codex, false));
    drop(asked);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_limit_of_claude_is_known_until_it_is_over() {
    let at_limit = |n: u32, until_ms: i64, kind: &str| {
        let mut row = line(
            "assistant",
            n,
            json!([{"type": "text", "text": "You've hit your limit"}]),
        );
        row["isApiErrorMessage"] = json!(true);
        row["error"] = json!("rate_limit");
        row["apiError"] = json!("usage_limit_reached");
        row["quotaLimits"] =
            json!({"status": "rejected", "resetsAt": until_ms / 1000, "rateLimitType": kind});
        row
    };
    let soon = (Moment::now().ms as i64 / 1000 + 3600) * 1000;
    let read = |room: &Room| {
        let db = room.rig.host.open_db().unwrap();
        SessionAgents::read(&db, &room.id, |_| true, None).unwrap()
    };

    // Only one model: that says nothing about the other sessions.
    let room = Room::new().await;
    write_line(&room.transcript, at_limit(3, soon, "seven_day_opus"));
    room.claude
        .note(json!({"event": "StopFailure", "error": "rate_limit"}))
        .await;
    let limit = |one_model| Limit {
        until_ms: Some(soon),
        one_model,
    };
    assert_eq!(room.page().await.current.limit, Some(limit(true)));
    write_line(&room.transcript, at_limit(4, soon, "five_hour"));
    assert_eq!(room.page().await.current.limit, Some(limit(false)));
    assert!(!read(&room).agents[0].limited);

    room.switch(Codex, false).await.unwrap();
    let now = read(&room);
    assert_eq!(now.claude_is_back_ms, Some(soon));
    let limited: Vec<_> = now
        .agents
        .iter()
        .map(|a| (a.is_current, a.limited))
        .collect();
    assert_eq!(limited, [(false, true), (true, false), (false, false)]);
    let _seen = room.opens().await;
    assert_eq!(room.page().await.current.limit, None);

    // Whoever goes back tries it again.
    room.switch(SessionAgent::Claude, false).await.unwrap();
    let now = read(&room);
    assert!(now.agents[0].is_current && !now.agents[0].limited);
    assert_eq!(now.claude_is_back_ms, None);
}
