//! What an agent hears about who sent or decided something, over the real
//! socket of the hooks.

use super::history_tests::{Claude, rig_with};
use super::*;
use crate::claude_sessions::activity;
use serde_json::{Value, json};

const FROM_MAI: &str = "by Mai (BA) from another computer at ";

/// What stands next to the message then.
fn told(answer: Option<Value>, event: &str) -> String {
    let answer = answer.expect("it hears something");
    let said = &answer["hookSpecificOutput"];
    assert_eq!(said["hookEventName"], event);
    said["additionalContext"].as_str().unwrap().to_string()
}

fn submits(prompt: &str) -> Value {
    json!({"event": "UserPromptSubmit", "prompt": prompt, "prompt_id": "p1"})
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_hears_who_it_is_only_in_a_shared_session() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let joins = async |viewer: Viewer| {
        let (out, seen) = out_channel();
        let opened = sessions.open(&id, viewer.clone(), 100, 30, out).await;
        opened.unwrap();
        sessions.hub.begin(&id);
        (viewer, seen)
    };
    let mai = Viewer::new("c1", "Mai", "BA").paired_as("a1b2".into());
    sessions.set_shared(&id, true);
    let (mai, _mai_sees) = joins(mai).await;
    let (host, _host_sees) = joins(Viewer::new(LOCAL_VIEWER, "An", "PO")).await;
    let claude = Claude::of(&rig).await;
    let types = async |who: &Viewer, keys: &str| {
        let typed = sessions.write(&id, &who.id, keys.as_bytes()).await;
        typed.unwrap();
    };

    types(&mai, "use Postgres\r").await;
    let note = told(
        claude.asks(submits("use Postgres")).await,
        "UserPromptSubmit",
    );
    let mais = format!("Owlroom: the message \"use Postgres\" was sent {FROM_MAI}");
    assert!(note.starts_with(&mais), "{note}");
    types(&host, "no, SQLite\r").await;
    let note = told(claude.asks(submits("no, SQLite")).await, "UserPromptSubmit");
    assert!(
        note.contains("sent by An (PO) on this computer at "),
        "{note}"
    );
    // Claude's own words to itself are nobody's message.
    let own = submits("<task-notification>done</task-notification>");
    assert_eq!(claude.asks(own).await, None);
    let mut inner = submits("inner");
    inner["subagent"] = json!(true);
    assert_eq!(claude.asks(inner).await, None);

    // As Claude Code sends it: the plan is not in the second one.
    let plan = |event: &str| {
        let input = match event {
            "PermissionRequest" => json!({"plan": "# Tax", "planFilePath": "/h/plans/a.md"}),
            _ => json!({}),
        };
        let note = json!({"hook_event_name": event, "tool_name": "ExitPlanMode",
                          "tool_input": input, "prompt_id": "p1"});
        serde_json::to_value(hook::read_note(&note).unwrap()).unwrap()
    };
    assert_eq!(claude.asks(plan("PermissionRequest")).await, None);
    types(&mai, "\r").await;
    let note = told(claude.asks(plan("PostToolUse")).await, "PostToolUse");
    let mais = format!("Owlroom: this plan was approved {FROM_MAI}");
    assert!(note.starts_with(&mais), "{note}");
    // Nothing for a tool that nobody was asked about.
    let read = json!({"event": "PostToolUse", "call": "c2", "reason": "confirm"});
    assert_eq!(claude.asks(read).await, None);

    // Nothing at all once it is private, as for everybody who works alone.
    sessions.set_shared(&id, false);
    types(&host, "go on\r").await;
    assert_eq!(claude.asks(submits("go on")).await, None);
    assert_eq!(claude.asks(plan("PermissionRequest")).await, None);
    types(&host, "\r").await;
    assert_eq!(claude.asks(plan("PostToolUse")).await, None);
    let typed = String::from_utf8(read_input(&rig)).unwrap();
    assert!(
        !typed.contains("Mai") && !typed.contains("Owlroom"),
        "{typed}"
    );

    // The history has the pairing too, on this computer only.
    let events = || {
        let db = rig.host.open_db().unwrap();
        let all = db.list_claude_session_events(std::slice::from_ref(&id), None, 99);
        all.unwrap()
    };
    // Messages and decisions are written down by different threads.
    let all_there = || {
        let all = events();
        let count = |kind: &str| all.iter().filter(|row| row.event.kind == kind).count();
        (count("plan_approved"), count("message")) == (2, 3)
    };
    until("both plans and all messages", all_there).await;
    let pairing = |text: &str, kind: &str| {
        let all = events().into_iter().map(|row| row.event);
        let mut found = all.filter(|event| event.kind == kind && event.text == text);
        found.next().unwrap().pairing
    };
    assert_eq!(pairing("use Postgres", "message"), "a1b2");
    assert_eq!(pairing("no, SQLite", "message"), "");
    assert_eq!(pairing("Tax", "plan_approved"), "a1b2");
    let list = sessions.list_activity(&id, false, None, None, false).await;
    let list = list.unwrap();
    let plain = serde_json::to_string(&list).unwrap();
    assert!(plain.contains("use Postgres") && !plain.contains("a1b2"));
    let own = serde_json::to_value(activity::HostActivityPage::from(list)).unwrap();
    let own = own["entries"].as_array().unwrap();
    let said = |text: &str| own.iter().find(|entry| entry["text"] == text).unwrap();
    assert_eq!(said("use Postgres")["pairing"], "a1b2");
    assert_eq!(said("use Postgres")["who"]["name"], "Mai");
    assert_eq!(said("no, SQLite").get("pairing"), None);

    // The same for what is told at once.
    let heard = lock(&rig.host.activity).clone();
    let new = heard.iter().find(|entry| entry.text == "use Postgres");
    let new = new.unwrap();
    let mut event = new.host_event();
    assert_eq!(event["entry"]["pairing"], "a1b2");
    assert!(!new.event().to_string().contains("a1b2"));
    activity::redact_for_remote(&mut event);
    assert_eq!(event, new.event());

    // Neither do other machines get it when they ask, nor clients of a server.
    sessions.set_shared(&id, true);
    let params = json!({"chat_session_id": id});
    for remote in [true, false] {
        let (out, _keep) = out_channel();
        let call = sessions.rpc("list_claude_session_activity", &params, &mai, &out, remote);
        let page = call.await.unwrap().unwrap().to_string();
        assert!(page.contains("use Postgres") && !page.contains("a1b2"));
    }
    sessions.stop_all().await;
}

fn read_input(rig: &Rig) -> Vec<u8> {
    read(&rig.file("input"))
}
