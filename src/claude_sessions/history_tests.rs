//! The history of a session, with hooks over the real socket.

use super::*;
use crate::agent_mcp::protocol::BridgeRequest;
use crate::db::Database;
use crate::db::test_support::{make_repo, make_workspace};
use crate::model::ClaudeSessionPrompt;
use serde_json::{Value, json};

pub(super) struct Claude {
    addr: String,
    token: String,
}

impl Claude {
    /// What this process was given to call its hooks with.
    pub(super) async fn of(rig: &Rig) -> Self {
        let file = rig.file("hook");
        until("credentials", || !read(&file).is_empty()).await;
        let credentials = String::from_utf8(read(&file)).unwrap();
        let (addr, token) = credentials.split_once('\n').unwrap();
        Self {
            addr: addr.to_string(),
            token: token.to_string(),
        }
    }

    pub(super) async fn note(&self, event: Value) {
        self.asks(event).await;
    }

    /// What the hook gives back to the program that called it.
    pub(super) async fn asks(&self, event: Value) -> Option<Value> {
        let request = BridgeRequest {
            token: self.token.clone(),
            payload: BridgePayload::HookEvent { input: event },
        };
        let sent = crate::agent_mcp::server::send_to_bridge(&self.addr, &request).await;
        let answer = sent.unwrap();
        assert!(answer.ok);
        answer.data
    }

    pub(super) async fn submits(&self, prompt: &str) {
        self.note(json!({"event": "UserPromptSubmit", "prompt": prompt}))
            .await;
    }
}

/// A session with a row in a real database.
fn rig() -> (Rig, String) {
    rig_with("", |_| {})
}

pub(super) fn rig_with(first: &str, change: impl FnOnce(&mut FakeHost)) -> (Rig, String) {
    let script = format!(
        "{first}stty raw -echo; rm -f hook; printf '%s\\n%s' \"${}\" \"${}\" > hook.new; mv hook.new hook; {ECHOING}",
        hook::ENV_ADDR,
        hook::ENV_AUTH
    );
    let mut id = String::new();
    let rig = Rig::with(&script, |host| {
        let path = host.dir.join("test.db");
        let db = Database::open(&path).unwrap();
        db.insert_repository(&make_repo("r1", "/tmp/r1", "r1"))
            .unwrap();
        db.insert_workspace(&make_workspace("w1", "r1", "one"))
            .unwrap();
        id = db.create_chat_session("w1").unwrap().id;
        host.db = Some(path);
        host.hooks = true;
        change(host);
    });
    (rig, id)
}

pub(super) async fn enter(rig: &Rig, id: &str, name: &str) -> (Viewer, Receiver<PtyOut>) {
    let (out, seen) = out_channel();
    let viewer = Viewer::new(name, name, "BA");
    let opened = rig.sessions.open(id, viewer.clone(), 100, 30, out).await;
    opened.unwrap();
    // The script draws no input box.
    rig.sessions.hub.begin(id);
    (viewer, seen)
}

async fn stored(rig: &Rig, id: &str, count: usize) -> Vec<ClaudeSessionPrompt> {
    let last = || rig.sessions.get(id).and_then(|s| s.last_prompt);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let list = rig.sessions.list_prompts(id, None, None).await.unwrap();
        if list.len() == count && last().map(|p| p.id) == list.last().map(|p| p.id) {
            return list;
        }
        assert!(Instant::now() < deadline, "{} prompts", list.len());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn everyone_sees_who_sent_what() {
    let (rig, id) = rig();
    let (mai, _mai_sees) = enter(&rig, &id, "Mai").await;
    let (binh, _binh_sees) = enter(&rig, &id, "Binh").await;
    let claude = Claude::of(&rig).await;
    let types = async |who: &Viewer, keys: &str| {
        let typed = rig.sessions.write(&id, &who.id, keys.as_bytes()).await;
        typed.unwrap();
    };
    claude.note(json!({"event": "SessionStart"})).await;
    assert_eq!(rig.sessions.get(&id).unwrap().last_prompt, None);

    types(&mai, "/cost\r").await;
    types(&binh, "/mine\r").await;
    claude.submits("/mine").await;
    types(&mai, "\x1b[200~Xin chào\ncác bạn\x1b[201~\r").await;
    // Binh's is queued; both hooks come after his Enter, in either order.
    types(&binh, "tiếp đi\r").await;
    claude.submits("tiếp đi").await;
    claude.submits("Xin chào\ncác bạn").await;
    let subagent = json!({"event": "UserPromptSubmit", "prompt": "inner", "subagent": true});
    claude.note(subagent).await;
    claude.submits("a reminder Claude set itself").await;

    let prompts = stored(&rig, &id, 4).await;
    let seen: Vec<_> = prompts
        .iter()
        .map(|p| (p.name.as_str(), p.role.as_str(), p.text.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            ("Binh", "BA", "/mine"),
            ("Binh", "BA", "tiếp đi"),
            ("Mai", "BA", "Xin chào\ncác bạn"),
            ("", "", "a reminder Claude set itself"),
        ]
    );
    let typed = String::from_utf8(read(&rig.file("input"))).unwrap();
    assert!(!typed.contains("Mai") && !typed.contains("Binh"));

    // Named after the first prompt that is not a command, once.
    assert_eq!(*lock(&rig.host.names), ["tiếp đi"]);
    let db = rig.host.open_db().unwrap();
    let row = db.get_chat_session(&id).unwrap().unwrap();
    assert_eq!((row.name.as_str(), row.name_edited), ("tiếp đi", false));

    // The event carries it, and after a new start it is still there.
    let last = rig.sessions.get(&id).unwrap().last_prompt.unwrap();
    assert_eq!(last.preview, "a reminder Claude set itself");
    let told = lock(&rig.host.changes).last().unwrap().last_prompt.clone();
    assert_eq!(told, Some(last.clone()));
    // And what the session is about.
    let first = |s: &LiveSession| s.first_prompt.clone().map(|p| (p.preview, p.name));
    let about = Some(("tiếp đi".to_string(), "Binh".to_string()));
    assert_eq!(first(&rig.sessions.get(&id).unwrap()), about);
    rig.sessions.stop(&id).await;
    assert_eq!(rig.sessions.get(&id), None);
    let _again = enter(&rig, &id, "Mai").await;
    assert_eq!(rig.sessions.get(&id).unwrap().last_prompt, Some(last));
    assert_eq!(first(&rig.sessions.get(&id).unwrap()), about);
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_sent_by_the_app_carries_its_sender() {
    let (rig, id) = rig();
    let lan = Viewer::new(LOCAL_VIEWER, "Lan", "PO");
    let sessions = rig.sessions.clone();
    let sending = {
        let (id, lan) = (id.clone(), lan.clone());
        tokio::spawn(async move { sessions.send_prompt(&id, "run\nall tests", lan).await })
    };
    let claude = Claude::of(&rig).await;
    claude.note(json!({"event": "SessionStart"})).await;
    sending.await.unwrap().unwrap();
    let (_binh, _sees) = enter(&rig, &id, "Binh").await;
    rig.sessions.write(&id, "Binh", b"\r").await.unwrap();
    claude.submits("run\nall tests").await;
    let prompts = stored(&rig, &id, 1).await;
    assert_eq!((&*prompts[0].name, &*prompts[0].role), ("Lan", "PO"));
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_history_is_as_private_as_the_session() {
    let (rig, id) = rig();
    let db = rig.host.open_db().unwrap();
    for n in 0..3 {
        let prompt = crate::model::ClaudePromptSender {
            sent_at_ms: n,
            name: "Mai".into(),
            role: "BA".into(),
            text: "x".into(),
            ..Default::default()
        };
        db.add_claude_session_prompt(&id, &prompt).unwrap();
    }
    let (out, _seen) = out_channel();
    let ask = async |viewer: &str, params: Value| {
        let viewer = Viewer::new(viewer, viewer, "");
        let remote = !viewer.is_local();
        let method = "list_claude_session_prompts";
        let answer = rig.sessions.rpc(method, &params, &viewer, &out, remote);
        answer.await.unwrap()
    };
    rig.sessions.set_shared(&id, false);
    let of = json!({"chat_session_id": id});
    assert_eq!(ask("c1", of.clone()).await, Err(NOT_FOUND.to_string()));
    let mine = ask(LOCAL_VIEWER, of.clone()).await.unwrap();
    assert_eq!(mine.as_array().unwrap().len(), 3);
    rig.sessions.set_shared(&id, true);
    assert_eq!(ask("c1", of).await.unwrap(), mine);
    let page = json!({"chat_session_id": id, "before_id": mine[2]["id"], "limit": 1});
    assert_eq!(ask("c1", page).await.unwrap(), json!([mine[1]]));
}

/// What other sessions write is Claude's business: no person sent it, and it
/// must not take the name of somebody who pressed Enter just before.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_of_another_session_is_nobodys_prompt() {
    let (rig, id) = rig();
    let (_mai, _sees) = enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    claude.note(json!({"event": "SessionStart"})).await;
    let peer = r#"<cross-session-message from="uds:\\.\pipe\cc-1" from-name="silver-woad-68" from-mode="default">
the build is green
</cross-session-message>"#;
    claude.note(json!({"event": "Stop"})).await;
    let waits = |id: &str| rig.sessions.get(id).unwrap().waiting.is_some();
    assert!(waits(&id));
    claude.submits(peer).await;
    // It works again, for whomever.
    assert!(!waits(&id));
    let live = rig.sessions.get(&id).unwrap();
    assert!(live.last_prompt.is_none());
    assert!(!rig.sessions.hub.has_draft(&id));
    assert!(lock(&rig.host.names).is_empty());

    // Mai completed a name, so her line is not known word for word.
    rig.sessions
        .write(&id, "Mai", b"look at @lo\t")
        .await
        .unwrap();
    rig.sessions.write(&id, "Mai", b"\r").await.unwrap();
    claude.submits(peer).await;
    claude.submits("look at @login.ts").await;
    let prompts = stored(&rig, &id, 1).await;
    let of = (&*prompts[0].name, &*prompts[0].text);
    assert_eq!(of, ("Mai", "look at @login.ts"));
    rig.sessions.stop_all().await;
}

/// `@` with a name opens Claude's list of suggestions, and Enter would pick
/// one instead of sending. A space closes the list.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_at_the_end_does_not_swallow_enter() {
    let (rig, id) = rig();
    let (_mai, _sees) = enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    claude.note(json!({"event": "SessionStart"})).await;
    let mut typed = Vec::new();
    for (text, space) in [
        ("ask @Hieu", " "),
        ("@Hieu", " "),
        ("see (@src/a.ts", " "),
        ("see @\"my notes/a", " "),
        ("$draw", " "),
        ("$draw a cat", ""),
        ("ask @Hieu now", ""),
        ("ask @Hieu ", ""),
        ("ask\n@Hieu\n", ""),
        ("plain", ""),
    ] {
        let lan = Viewer::new(LOCAL_VIEWER, "Lan", "PO");
        rig.sessions.send_prompt(&id, text, lan).await.unwrap();
        typed.extend(format!("\x1b[200~{text}\x1b[201~{space}\r").into_bytes());
        claude.submits(text.trim_end()).await;
    }
    let input = rig.file("input");
    until("all prompts", || read(&input).len() >= typed.len()).await;
    let shown = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    assert_eq!(shown(&read(&input)), shown(&typed));
    let prompts = stored(&rig, &id, 10).await;
    assert!(prompts.iter().all(|p| p.name == "Lan"));
    assert_eq!(prompts[0].text, "ask @Hieu");
    rig.sessions.stop_all().await;
}
