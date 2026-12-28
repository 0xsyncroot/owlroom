//! Leads, what they open, and the people they mention.

use super::history_tests::{Claude, enter, rig_with};
use super::*;
use crate::claude_sessions::chat::{Receiver as _, Reply};
use crate::claude_sessions::lead;
use crate::claude_sessions::sharing::Scope;
use crate::claude_sessions::tagging::By;
use crate::claude_sessions::team::Personal;
use crate::model::{ChatSession, Person, SessionStatus};
use serde_json::{Value, json};
use tokio::sync::broadcast;

const TAGGED: &str = "claude-session-tagged";

fn tool_call(name: &str, task: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params":
        {"name": "open_session", "arguments": {"name": name, "task": task}}})
}

/// What Claude reads as the answer of the tool.
async fn call(rig: &Rig, lead: &str, message: Value) -> String {
    let pty_id = rig.sessions.get(lead).map_or(0, |live| live.pty_id);
    let answer = match lead::tool_of(&rig.sessions, lead, pty_id).receive(message) {
        Reply::Later { answer, .. } => answer.await.unwrap(),
        Reply::With(answer) => answer,
        _ => panic!("no answer"),
    };
    answer["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .into()
}

fn events(rig: &Rig, name: &str) -> Vec<Value> {
    let emitted = lock(&rig.host.emitted);
    let of_name = emitted.iter().filter(|(event, _)| event == name);
    of_name.map(|(_, payload)| payload.clone()).collect()
}

/// The next event `name` as `viewer` gets it, if there is one.
fn told(
    rig: &Rig,
    events: &mut broadcast::Receiver<Value>,
    name: &str,
    viewer: &Viewer,
) -> Option<Value> {
    while let Ok(event) = events.try_recv() {
        if event["event"] == name
            && let Personal::Changed(event) = rig.sessions.personal(viewer, &event)
        {
            return Some(event["payload"].clone());
        }
    }
    None
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lead_opens_sessions_that_begin_with_their_task() {
    // The task is an argument of the start.
    let (rig, plain) = rig_with("", |host| host.paste = false);
    let sessions = &rig.sessions;
    sessions.viewer_joined(Viewer::new("c1", "Analysis", "BA"));
    let first = sessions.create_lead("w1").await.unwrap();
    let second = sessions.create_lead("w1").await.unwrap();
    assert_eq!([&*first.name, &*second.name], ["Lead", "Lead 2"]);
    let _in_plain = enter(&rig, &plain, "Mai").await;

    let lead = second.id;
    let ended = call(&rig, &lead, tool_call("More", "work")).await;
    assert_eq!(ended, "Not opened: This session has ended");
    let _in_lead = enter(&rig, &lead, "Mai").await;
    assert!(sessions.get(&lead).unwrap().is_lead);
    lock(&rig.host.prompts).clear();
    // A person is called so already.
    let answer = call(&rig, &lead, tool_call("Analysis", "find it, +Analysis")).await;
    assert_eq!(answer, "Opened. Its name is \"Analysis 2\".");
    // The task stays word for word.
    let prompt = Some("find it, +Analysis".to_string());
    assert_eq!(*lock(&rig.host.prompts), [prompt]);
    let row = events(&rig, "chat-session-created").remove(0);
    assert_eq!(row["parent_session_id"], *lead);
    assert_eq!(row["claude_name"], "Analysis 2");
    let child = sessions.get(row["id"].as_str().unwrap()).unwrap();
    assert_eq!(child.parent_session_id, Some(lead.clone()));
    assert!(!child.is_lead);

    let host = Viewer::new(LOCAL_VIEWER, "Host", "");
    sessions.stop_with_children(&lead, host).await;
    let left: Vec<String> = sessions
        .list()
        .into_iter()
        .map(|s| s.chat_session_id)
        .collect();
    assert_eq!(left, [plain]);
    sessions.stop_all().await;
}

/// Nobody has to make a lead first: asking Claude in any chat is enough.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_without_a_name_opens_sessions_that_can_write_to_it() {
    let (rig, plain) = rig_with("", |host| {
        host.paste = false;
        let config = host.dir.join("config");
        std::fs::create_dir_all(config.join("sessions")).unwrap();
        host.env.push(("CLAUDE_CONFIG_DIR".into(), config.into()));
    });
    let sessions = &rig.sessions;
    let _in = enter(&rig, &plain, "Mai").await;
    let pty_id = sessions.get(&plain).unwrap().pty_id;
    let says = |message: &str| {
        let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
        let tool = lead::tool_of(sessions, &plain, pty_id);
        let Reply::With(answer) = tool.receive(list) else {
            panic!("no answer");
        };
        answer.to_string().contains(message)
    };
    assert!(!says("Your name is"));
    // Claude writes down what it calls itself as soon as it runs.
    let pid = sessions.running(&plain).unwrap().pty.pid.unwrap();
    let file = format!("config/sessions/{pid}.json");
    let known = json!({"sessionId": "a", "name": "one-3f", "startedAt": 1});
    std::fs::write(rig.dir.path().join(file), known.to_string()).unwrap();
    assert!(says("Your name is \\\"one-3f\\\""));
    assert_eq!(sessions.get(&plain).unwrap().claude_name, None);

    let answer = call(&rig, &plain, tool_call("Analysis", "find it")).await;
    assert_eq!(answer, "Opened. Its name is \"Analysis\".");
    let live = sessions.get(&plain).unwrap();
    assert_eq!(live.claude_name.as_deref(), Some("one-3f"));
    // The next start calls it so too.
    let saved = row(&rig, &plain);
    assert_eq!(saved.claude_name.as_deref(), Some("one-3f"));
    assert!(!saved.name_edited && !saved.is_lead);
    let child = events(&rig, "chat-session-created").remove(0);
    assert_eq!(child["parent_session_id"], *plain);
    sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_person_who_is_asked_is_told() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let join = |id: &str, name: &str| sessions.viewer_joined(Viewer::new(id, name, "SA"));
    let (hieu, phuoc) = (join("c1", "Hieu"), join("c2", "Phuoc"));
    assert_ne!(hieu.color, phuoc.color);
    let _mai = enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    let mut team = sessions.team_events();
    let mut asked_team = sessions.team_events();
    let asks = json!({"event": "PermissionRequest", "reason": "question", "call": "t1",
                      "detail": "Which one, @Hieu?", "said": "Which one, @Hieu?"});
    claude.note(asks.clone()).await;
    let tag = told(&rig, &mut team, TAGGED, &hieu).expect("Hieu is told");
    assert_eq!(tag["text"], "Which one, @Hieu?");
    assert_eq!(
        (&tag["by"], &tag["workspace_id"]),
        (&Value::Null, &json!("w1"))
    );
    assert_eq!(told(&rig, &mut asked_team, TAGGED, &phuoc), None);

    let seen_by = |viewer: &Viewer| {
        let rows = sessions.list().into_iter();
        let row = rows.map(|row| sessions.as_seen_by(row, viewer)).next();
        let row = row.unwrap();
        let names: Vec<String> = row.waiting_for.into_iter().map(|one| one.name).collect();
        (row.tagged, names)
    };
    assert_eq!(seen_by(&hieu), (true, vec!["Hieu".to_string()]));
    assert_eq!(seen_by(&phuoc), (false, vec!["Hieu".to_string()]));
    let done = json!({"event": "PostToolUse", "call": "t1", "reason": "question"});
    claude.note(done).await;
    assert_eq!(seen_by(&phuoc).1, Vec::<String>::new());

    // Nobody at another machine learns of a session that isn't shared.
    sessions.set_shared(&id, false);
    claude.note(asks).await;
    assert_eq!(told(&rig, &mut team, TAGGED, &hieu), None);
    assert_eq!(sessions.get(&id).unwrap().waiting_for, []);
    sessions.stop_all().await;
}

/// A lead often asks several people in one message.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_ends_the_wait_for_its_writer_only() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let join = |id: &str, name: &str| sessions.viewer_joined(Viewer::new(id, name, "SA"));
    let (hieu, phuoc, thao) = (join("c1", "Hieu"), join("c2", "Phuoc"), join("c3", "Thao"));
    let _mai = enter(&rig, &id, "Mai").await;
    let pty_id = sessions.get(&id).unwrap().pty_id;
    let says = |text: &str, by: By<'_>| {
        sessions.mentions(&id, pty_id, text, by, None, Moment::now());
        let asked = sessions.get(&id).unwrap().waiting_for.into_iter();
        asked.map(|one| one.name).collect::<Vec<_>>()
    };
    let all = "Which database, @Hieu? How many people, @Phuoc?";
    assert_eq!(says(all, By::Claude), ["Hieu", "Phuoc"]);
    assert_eq!(says("Postgres", By::Person(Some(&hieu))), ["Phuoc"]);
    assert_eq!(says("I pass it on", By::Claude), ["Phuoc"]);
    assert!(says("50", By::Person(Some(&phuoc))).is_empty());

    assert_eq!(says(all, By::Claude), ["Hieu", "Phuoc"]);
    assert_eq!(says("Ask @Hieu only", By::Person(Some(&thao))), ["Hieu"]);
    assert!(says("Never mind", By::Person(None)).is_empty());
    sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_lead_opens_is_shared_with_its_workspace() {
    let (rig, plain) = rig_with("", |_| {});
    // Everything is private at first, as in the app.
    let sessions = ClaudeSessions::new(false);
    sessions.set_host(rig.host.clone());
    let host = Viewer::new(LOCAL_VIEWER, "Host", "");
    let lead = sessions.create_lead("w1").await.unwrap().id;
    assert!(!sessions.is_shared(&lead));
    sessions.set_shared(&plain, false);
    let workspace = || Scope::Workspace("w1".into());
    let on = sessions.share_all(workspace(), true, &host).await.unwrap();
    let on: Vec<String> = on.into_iter().map(|one| one.chat_session_id).collect();
    assert!(on.contains(&lead) && !on.contains(&plain), "{on:?}");
    assert!(sessions.is_shared(&lead) && !sessions.is_shared(&plain));
    // Later ones too.
    let next = sessions.create_lead("w1").await.unwrap().id;
    assert!(sessions.is_shared(&next));
    sessions.share_all(workspace(), false, &host).await.unwrap();
    assert!(!sessions.is_shared(&next));
    let project = Scope::Project("r1".into());
    sessions.share_all(project, true, &host).await.unwrap();
    assert!(sessions.is_shared(&next) && !sessions.is_shared(&plain));
}

/// A lead that runs and is seen by nobody else.
async fn private_lead(change: impl FnOnce(&mut FakeHost)) -> (Rig, String) {
    let (rig, _) = rig_with("", |host| {
        host.paste = false;
        change(host);
    });
    let lead = rig.sessions.create_lead("w1").await.unwrap().id;
    let _ = enter(&rig, &lead, "Host").await;
    rig.sessions.set_shared(&lead, false);
    (rig, lead)
}

fn row(rig: &Rig, id: &str) -> ChatSession {
    let db = rig.host.open_db().unwrap();
    db.get_chat_session(id).unwrap().unwrap()
}

fn last_opened(rig: &Rig) -> String {
    let created = events(rig, "chat-session-created");
    created[0]["id"].as_str().unwrap().to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_private_lead_has_no_name_on_other_machines() {
    let (rig, lead) = private_lead(|_| {}).await;
    let sessions = &rig.sessions;
    // The next one there is the child's.
    Claude::of(&rig).await;
    std::fs::remove_file(rig.file("hook")).unwrap();
    call(&rig, &lead, tool_call("Analysis", "find it")).await;
    let child = last_opened(&rig);
    sessions.set_shared(&child, true);
    let claude = Claude::of(&rig).await;
    let taken = json!({"event": "UserPromptSubmit", "prompt": "find it", "prompt_id": "p1"});
    claude.note(taken).await;
    until("it is in the history", || {
        sessions.get(&child).unwrap().last_prompt.is_some()
    })
    .await;

    let mai = sessions.viewer_joined(Viewer::new("c1", "Mai", "BA"));
    let seen_by = async |viewer: &Viewer, remote: bool| {
        let (out, _seen) = out_channel();
        let of = json!({"chat_session_id": child, "with_children": true});
        let mut all = Vec::new();
        for method in [
            "list_claude_sessions",
            "list_claude_session_prompts",
            "list_claude_session_activity",
            "open_claude_session",
            "open_claude_chat",
        ] {
            let answer = sessions.rpc(method, &of, viewer, &out, remote).await;
            all.push(answer.unwrap().unwrap().to_string());
        }
        all
    };
    let host = Viewer::new(LOCAL_VIEWER, "", "");
    assert!(seen_by(&host, false).await[0].contains("\"Lead\""));
    for (at, seen) in seen_by(&mai, true).await.iter().enumerate() {
        assert!(!seen.contains("Lead"), "{at}: {seen}");
        assert!(!seen.contains(&lead), "{at}: {seen}");
    }
    let payload = json!(sessions.get(&child).unwrap());
    assert!(payload.to_string().contains("\"Lead\""));
    let event = json!({"event": "claude-session-changed", "payload": payload});
    let Personal::Changed(told) = sessions.personal(&mai, &event) else {
        panic!("as it is");
    };
    assert!(!told["payload"]["last_send"].to_string().contains("Lead"));
    assert_eq!(told["payload"]["last_prompt"]["name"], "");
    assert_eq!(told["payload"]["first_prompt"]["name"], "");

    // The same for what sessions write to each other.
    let chat = json!({
        "entries": [
            {"kind": "peer", "from": "Lead", "session_id": lead, "text": "hi"},
            {"kind": "delivery", "state": "held", "session": "Lead", "text": ""},
            {"kind": "idle", "done": true, "session": "Lead", "text": "What nobody sent here."},
        ],
        "queued": [{"from": "Lead", "text": "and"}, {"from": "Analysis", "text": "done"}],
    });
    let mut hidden = chat.clone();
    assert!(sessions.hide_names(&mut hidden));
    let nobody = json!({"kind": "peer", "from": "", "session_id": null, "text": "hi"});
    assert_eq!(hidden["entries"][0], nobody);
    assert_eq!(hidden["entries"][1]["session"], "");
    let nobody = json!({"kind": "idle", "done": true, "session": "", "text": ""});
    assert_eq!(hidden["entries"][2], nobody);
    assert_eq!(hidden["queued"][0]["from"], "");
    assert_eq!(hidden["queued"][1], chat["queued"][1]);
    // Once the lead is shared, everybody may know it.
    sessions.set_shared(&lead, true);
    assert!(!sessions.hide_names(&mut chat.clone()));
    sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_name_may_begin_another() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let join = |id: &str, name: &str| sessions.viewer_joined(Viewer::new(id, name, "BA"));
    let (mai, mai_anh) = (join("c1", "Mai"), join("c2", "Mai Anh"));
    let _in = enter(&rig, &id, "Host").await;
    let pty_id = sessions.get(&id).unwrap().pty_id;
    let mut team = sessions.team_events();
    let says = |by| {
        let now = Moment::now();
        sessions.mentions(&id, pty_id, "I am @Mai Anh", by, None, now);
    };
    says(By::Person(Some(&mai_anh)));
    assert_eq!(told(&rig, &mut team, TAGGED, &mai), None);
    says(By::Claude);
    assert!(told(&rig, &mut team, TAGGED, &mai_anh).is_some());

    // In a private session only the host is told.
    sessions.set_me(&Viewer::new(LOCAL_VIEWER, "Mai", ""));
    sessions.set_shared(&id, false);
    lock(&rig.host.emitted).clear();
    says(By::Claude);
    assert_eq!(events(&rig, TAGGED), Vec::<Value>::new());
    sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_left_of_a_session_that_did_not_start() {
    let (rig, lead) = private_lead(|_| {}).await;
    rig.host.broken.store(true, Ordering::SeqCst);
    let answer = call(&rig, &lead, tool_call("Analysis", "find it")).await;
    assert_eq!(answer, "Not opened: Claude is not installed");
    let child = row(&rig, &last_opened(&rig));
    assert_eq!(child.status, SessionStatus::Archived);
    let told = events(&rig, "chat-session-created");
    assert_eq!(
        told.last().unwrap()["status"],
        json!(SessionStatus::Archived)
    );
    let page = rig.sessions.list_activity(&lead, true, None, None, false);
    let kinds: Vec<String> = page
        .await
        .unwrap()
        .entries
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert!(!kinds.contains(&"opened_session".to_string()), "{kinds:?}");
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_is_being_opened_ends_with_its_lead() {
    let (rig, lead) = private_lead(|host| host.prepare_delay = Duration::from_millis(400)).await;
    let opening = call(&rig, &lead, tool_call("Analysis", "find it"));
    let stopping = async {
        until("it is being opened", || {
            !events(&rig, "chat-session-created").is_empty()
        })
        .await;
        let host = Viewer::new(LOCAL_VIEWER, "Host", "");
        rig.sessions.stop_with_children(&lead, host).await;
    };
    let (answer, ()) = tokio::join!(opening, stopping);
    assert!(answer.starts_with("Not opened"), "{answer}");
    assert!(rig.sessions.list().is_empty());
    let child = row(&rig, &last_opened(&rig));
    assert_eq!(child.status, SessionStatus::Archived);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_removed_lead_opened_stands_alone_and_stays_private() {
    let (rig, lead) = private_lead(|_| {}).await;
    let sessions = &rig.sessions;
    call(&rig, &lead, tool_call("Analysis", "find it")).await;
    let child = last_opened(&rig);
    let host = Viewer::new(LOCAL_VIEWER, "Host", "");
    let share = async |scope| sessions.share_all(scope, true, &host).await.unwrap();
    share(Scope::Workspace("w1".into())).await;
    assert!(!sessions.is_shared(&child));
    sessions.stop(&lead).await;
    sessions.removed(&lead).await;
    assert_eq!(row(&rig, &child).parent_session_id, None);
    assert_eq!(sessions.get(&child).unwrap().parent_session_id, None);
    assert!(!sessions.is_shared(&child), "nothing shows by removing it");

    // Another lead that was never private: its child goes with the workspace.
    let open = sessions.create_lead("w1").await.unwrap().id;
    let _in = enter(&rig, &open, "Host").await;
    call(&rig, &open, tool_call("Second", "find it")).await;
    let second = events(&rig, "chat-session-created").pop().unwrap();
    let second = second["id"].as_str().unwrap();
    sessions.removed(&open).await;
    assert!(sessions.is_shared(second));
    sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_people_never_have_one_name() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let join = |id: &str, pairing: &str| {
        sessions.viewer_joined(Viewer::new(id, "Mai", "").paired_as(pairing.into()))
    };
    assert_eq!(join("c1", "a").name, "Mai");
    sessions.left_team("c1", Vec::new());
    assert_eq!(join("c2", "b").name, "Mai 2", "Mai may come back");
    assert_eq!(join("c3", "a").name, "Mai");
    // The host takes the name of somebody who is here.
    let host = Viewer::new(LOCAL_VIEWER, "mai", "");
    sessions.set_me(&host);
    let names: Vec<String> = sessions.team.people().into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["mai 3", "Mai 2", "Mai"]);
    // Also in what they send.
    assert_eq!(sessions.colored(host).name, "mai 3");
    // Another name counts at once, for the others too.
    let renamed = Viewer::new(LOCAL_VIEWER, "Long", "Lead");
    assert_eq!(sessions.person_here(renamed).name, "Long");
    let host = sessions.team.people().into_iter().find(|p| p.is_local());
    assert_eq!(host.unwrap().name, "Long");

    // Also in the sessions that are open already.
    let _in = enter(&rig, &id, LOCAL_VIEWER).await;
    lock(&rig.host.changes).clear();
    let renamed = Viewer::new(LOCAL_VIEWER, "Phuoc", "SA");
    let host = sessions.person_here(renamed.clone());
    let own = |s: &LiveSession| s.viewers.iter().find(|v| v.is_local()).cloned();
    assert_eq!(own(&sessions.get(&id).unwrap()), Some(host.clone()));
    until("the others are told", || {
        let changes = lock(&rig.host.changes);
        changes.last().and_then(own) == Some(host.clone())
    })
    .await;
    sessions.write(&id, LOCAL_VIEWER, b"hello\r").await.unwrap();
    let sent = sessions.get(&id).unwrap().last_send.unwrap();
    assert_eq!(sent.viewer.name, "Phuoc");
    lock(&rig.host.changes).clear();
    sessions.person_here(renamed);
    assert!(lock(&rig.host.changes).is_empty(), "nothing new");
    let long = "x".repeat(1_000_001);
    let refused = sessions.send_prompt(&id, &long, join("c4", "a")).await;
    assert!(refused.unwrap_err().contains("too long"));
}

/// Nobody has to connect again for it.
#[tokio::test(flavor = "multi_thread")]
async fn somebody_with_a_new_name_is_still_the_same_person() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let one = |id: &str, pairing: &str, name: &str| {
        Viewer::new(id, name, "").paired_as(pairing.to_string())
    };
    let vdi = sessions.viewer_joined(one("c1", "a", "vdi-7"));
    let mai = sessions.viewer_joined(one("c2", "b", "Mai"));
    let (out, _terminal) = out_channel();
    let opened = sessions.open(&id, vdi.clone(), 100, 30, out).await;
    opened.unwrap();
    let _host_in = enter(&rig, &id, LOCAL_VIEWER).await;
    let pty_id = sessions.get(&id).unwrap().pty_id;
    let mut team = sessions.team_events();
    let says = |text: &str| {
        sessions.mentions(&id, pty_id, text, By::Claude, None, Moment::now());
    };
    says("Which database, @vdi-7? And @Mai?");
    assert_eq!(sessions.tags_waiting_for(&mai).len(), 1);

    let given = Person::new("Mai", "BA").with_emoji("🦊");
    let shown = sessions.person_renamed("a", &given).unwrap();
    let expected = Person::new("Mai 2", "BA").with_emoji("🦊");
    assert_eq!(shown, expected, "there is a Mai already");
    let listed = |id: &str| {
        let team = sessions.list_team(&mai).into_iter();
        team.into_iter().find(|one| one.id == id).unwrap()
    };
    let now = listed("c1");
    assert_eq!((&*now.name, now.emoji.as_deref()), ("Mai 2", Some("🦊")));
    assert_eq!(now.color, vdi.color, "they keep their colour");
    let session = sessions.get(&id).unwrap();
    let inside = session.viewers.iter().find(|one| one.id == "c1").unwrap();
    assert_eq!((&*inside.name, &*inside.role), ("Mai 2", "BA"));
    let asked: Vec<&str> = session.waiting_for.iter().map(|one| &*one.name).collect();
    assert_eq!(asked, ["Mai 2", "Mai"]);

    // The connection goes on with the name it began with.
    assert_eq!(sessions.colored(vdi.clone()).name, "Mai 2");
    while team.try_recv().is_ok() {}
    says("@Mai 2, are you there?");
    assert!(told(&rig, &mut team, TAGGED, &vdi).is_some());

    // Whoever is away is told under the new name what came under the old one.
    sessions.viewer_left("c2");
    says("@Mai and you?");
    let id_of_mai = sessions.list_team(&Viewer::new(LOCAL_VIEWER, "", ""));
    let id_of_mai = id_of_mai.into_iter().find(|one| one.name == "Mai");
    let pairing = sessions.pairing_of(&id_of_mai.unwrap().id).unwrap();
    assert_eq!(pairing, "b");
    sessions.person_renamed("b", &Person::new("Bach", "SA"));
    let bach = sessions.viewer_joined(one("c3", "b", "Bach"));
    assert_eq!((&*bach.name, bach.color), ("Bach", mai.color));
    assert!(!sessions.tags_waiting_for(&bach).is_empty());
    assert_eq!(sessions.pairing_of("nobody"), None);
    assert_eq!(sessions.person_renamed("nobody", &given), None);

    // An empty name changes nothing, and taking the emoji back shows too.
    let shown = sessions
        .person_renamed("a", &Person::new("", "BA"))
        .unwrap();
    assert_eq!(shown, Person::new("Mai 2", "BA"));
    assert_eq!(listed("c1").emoji, None);
    sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lead_gets_its_first_prompt_when_it_knows_its_tool() {
    let (rig, id) = rig_with("", |host| host.args = vec!["OWLROOM_LEAD_TOKEN".into()]);
    let sessions = &rig.sessions;
    let _in = enter(&rig, &id, LOCAL_VIEWER).await;
    let hello = json!({"event": "SessionStart"});
    Claude::of(&rig).await.note(hello.clone()).await;
    let me = || Viewer::new(LOCAL_VIEWER, "Host", "");
    let shown = |text: &str| {
        let shown = crate::claude_sessions::prompt::shown_text(&sessions.hub, &id, 100_000);
        shown.is_some_and(|all| all.contains(text))
    };
    let first = tokio::spawn({
        let (sessions, id, me) = (sessions.clone(), id.clone(), me());
        async move { sessions.send_prompt(&id, "split this up", me).await }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!shown("splitthisup") && !first.is_finished());
    let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    let pty_id = sessions.get(&id).unwrap().pty_id;
    lead::tool_of(sessions, &id, pty_id).receive(list);
    first.await.unwrap().unwrap();
    assert!(shown("splitthisup"));

    // One that never asks gets it all the same, and waits only once.
    std::fs::remove_file(rig.dir.path().join("hook")).unwrap();
    sessions.stop(&id).await;
    let _in = enter(&rig, &id, LOCAL_VIEWER).await;
    Claude::of(&rig).await.note(hello).await;
    sessions.send_prompt(&id, "go on now", me()).await.unwrap();
    let begun = Instant::now();
    sessions.send_prompt(&id, "and then", me()).await.unwrap();
    assert!(begun.elapsed() < Duration::from_millis(1500));
}

/// Whom a session waits for is there to see. It holds nobody up.
#[tokio::test(flavor = "multi_thread")]
async fn a_tag_does_not_keep_others_from_writing() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let hieu = sessions.viewer_joined(Viewer::new("c1", "Hieu", "SA"));
    let (mai, _terminal) = enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    claude.note(json!({"event": "SessionStart"})).await;
    let pty_id = sessions.get(&id).unwrap().pty_id;
    let asks = "Which database, @Hieu?";
    sessions.mentions(&id, pty_id, asks, By::Claude, None, Moment::now());
    let waits_for = || sessions.get(&id).unwrap().waiting_for;
    assert_eq!(waits_for()[0].name, "Hieu");

    let host = Viewer::new(LOCAL_VIEWER, "", "");
    for (text, sender) in [("Go on", mai), ("Use the old one", host)] {
        sessions.send_prompt(&id, text, sender).await.unwrap();
        assert_eq!(waits_for()[0].name, "Hieu", "and it still says so");
    }
    sessions.send_prompt(&id, "Postgres", hieu).await.unwrap();
    sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn who_is_away_can_be_tagged_and_is_told_later() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let join = |id: &str, pairing: &str, name: &str| {
        sessions.viewer_joined(Viewer::new(id, name, "SA").paired_as(pairing.into()))
    };
    let _in = enter(&rig, &id, "Host").await;
    let pty_id = sessions.get(&id).unwrap().pty_id;
    let hieu = join("c1", "a", "Hieu");
    let mai = join("c2", "b", "Mai");
    let _mai_in = enter(&rig, &id, "c2").await;
    sessions.viewer_left("c1");
    sessions.viewer_left("c2");

    let host = Viewer::new(LOCAL_VIEWER, "", "");
    let away = |by: &Viewer| {
        let team = sessions.list_team(by).into_iter();
        let away = team.filter(|one| one.is_away).map(|one| one.name);
        let mut away: Vec<String> = away.collect();
        away.sort();
        away
    };
    assert_eq!(away(&host), ["Hieu", "Mai"]);
    let long = join("c3", "c", "Long");
    assert_eq!(away(&long), ["Mai"], "whose session is shared");

    let says = |text: &str| {
        sessions.mentions(&id, pty_id, text, By::Claude, None, Moment::now());
    };
    says("@Hieu which database?");
    says("@Hieu and @Mai, which port?");
    assert_eq!(sessions.get(&id).unwrap().waiting_for.len(), 2);

    // Another computer with that name is somebody else.
    let other = join("c4", "d", "Hieu");
    assert_eq!(other.name, "Hieu 2");
    assert!(sessions.tags_waiting_for(&other).is_empty());

    let back = join("c5", "a", "Hieu");
    assert_eq!((back.name.as_str(), back.color), ("Hieu", hieu.color));
    assert_eq!(away(&host), ["Mai"]);
    let (out, _seen) = out_channel();
    let nothing = json!({});
    let told = sessions.rpc("list_claude_tags", &nothing, &back, &out, true);
    let told = told.await.unwrap().unwrap();
    assert_eq!(told.as_array().unwrap().len(), 1, "the latest one: {told}");
    assert_eq!(told[0]["text"], "@Hieu and @Mai, which port?");
    assert_eq!(told[0]["chat_session_id"], json!(id));
    assert!(told[0]["at_ms"].is_u64());
    // Until they look.
    let opened = sessions.open(&id, back.clone(), 100, 30, out).await;
    opened.unwrap();
    assert!(sessions.tags_waiting_for(&back).is_empty());

    // What is private by now is told to nobody.
    sessions.set_shared(&id, false);
    let mai = join("c6", "b", &mai.name);
    assert!(sessions.tags_waiting_for(&mai).is_empty());
    sessions.set_shared(&id, true);
    assert_eq!(sessions.tags_waiting_for(&mai).len(), 1);

    // Whoever disconnects has left, also while the connection still ends.
    sessions.left_for_good("b");
    sessions.viewer_left("c6");
    assert_eq!(away(&host), [""; 0]);
    says("@Mai are you there?");
    assert!(sessions.tags_waiting_for(&mai).is_empty());
    sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn people_of_an_earlier_run_are_expected() {
    let (rig, _) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let seen = |hours: i64| (chrono::Utc::now() - chrono::Duration::hours(hours)).to_rfc3339();
    let one =
        |id: &str, pairing: &str, name: &str| Viewer::new(id, name, "BA").paired_as(pairing.into());
    let here = sessions.viewer_joined(one("c1", "a", "Hieu"));
    sessions.expect_people(vec![
        (here, seen(1)),
        (one("e1", "b", "Mai"), seen(30)),
        (one("e2", "c", "mai"), seen(3)),
        (one("e3", "d", "Long"), seen(24 * 8)),
        (one("e4", "e", "Phuoc"), "yesterday".into()),
    ]);
    let names = || {
        let people = sessions.team.people().into_iter();
        people.map(|one| one.name).collect::<Vec<_>>()
    };
    assert_eq!(names(), ["Hieu", "mai"]);
    let host = Viewer::new(LOCAL_VIEWER, "", "");
    let team = sessions.list_team(&host);
    let away: Vec<bool> = team.iter().map(|one| one.is_away).collect();
    assert_eq!(away, [false, true]);
    assert_eq!(sessions.viewer_joined(one("c2", "c", "mai")).name, "mai");
    assert_eq!(names(), ["Hieu", "mai"]);
    sessions.viewer_left("c2");
    sessions.room_closed();
    assert_eq!(names(), ["Hieu"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn somebody_is_idle_when_all_their_computers_are() {
    let (rig, _) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let one = |id: &str| Viewer::new(id, "Mai", "BA").paired_as("a".into());
    sessions.set_me(&Viewer::new(LOCAL_VIEWER, "Long", ""));
    for id in ["c1", "c2"] {
        sessions.viewer_joined(one(id));
    }
    let host = Viewer::new(LOCAL_VIEWER, "", "");
    let idle = || {
        let team = sessions.list_team(&host).into_iter();
        let idle = team.filter(|one| one.is_idle).map(|one| one.name);
        idle.collect::<Vec<_>>()
    };
    assert_eq!(idle(), [""; 0]);
    sessions.person_idle("c1", true);
    assert_eq!(idle(), [""; 0]);
    sessions.person_idle("c2", true);
    sessions.person_idle(LOCAL_VIEWER, true);
    assert_eq!(idle(), ["Long", "Mai"]);
    sessions.viewer_left("c1");
    sessions.person_idle("c2", false);
    assert_eq!(idle(), ["Long"]);
    // Gone is not idle, and whoever comes back is there.
    sessions.person_idle("c2", true);
    sessions.viewer_left("c2");
    sessions.person_idle(LOCAL_VIEWER, false);
    assert_eq!(idle(), [""; 0]);
    sessions.viewer_joined(one("c2"));
    assert_eq!(idle(), [""; 0]);
}
