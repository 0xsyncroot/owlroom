//! The history of a session: decisions from hooks over the real socket, and
//! who came and went.

use super::history_tests::{Claude, enter, rig_with};
use super::*;
use crate::claude_sessions::activity::Activity;
use serde_json::{Value, json};

/// `who: kind text (detail)`, in the order of the list.
fn told(entries: &[Activity]) -> Vec<String> {
    let told = entries.iter().map(|entry| {
        let who = entry.who.as_ref().map_or("?", |who| &who.name);
        let detail = entry.detail.as_deref();
        let detail = detail.map_or(String::new(), |detail| format!(" ({detail})"));
        format!("{who}: {} {}{detail}", entry.kind, entry.text)
    });
    told.collect()
}

async fn listed(rig: &Rig, id: &str, count: usize) -> Vec<Activity> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let list = rig.sessions.list_activity(id, false, None, None, false);
        let list = list.await.unwrap().entries;
        if list.len() >= count {
            return list;
        }
        assert!(Instant::now() < deadline, "only {:?}", told(&list));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn asks(call: &str, reason: &str, detail: &str) -> Value {
    json!({"event": "PermissionRequest", "call": call, "reason": reason, "detail": detail,
           "prompt_id": "p1"})
}

#[tokio::test(flavor = "multi_thread")]
async fn everyone_can_check_who_decided_what() {
    let (rig, id) = rig_with("", |_| {});
    let sessions = &rig.sessions;
    let (mai, mai_sees) = enter(&rig, &id, "Mai").await;
    listed(&rig, &id, 1).await;
    let (host, _host_sees) = enter(&rig, &id, LOCAL_VIEWER).await;
    let claude = Claude::of(&rig).await;
    let types = async |who: &Viewer, keys: &str| {
        let typed = sessions.write(&id, &who.id, keys.as_bytes()).await;
        typed.unwrap();
    };
    types(&mai, "go\r").await;
    let go = json!({"event": "UserPromptSubmit", "prompt": "go", "prompt_id": "p1"});
    claude.note(go).await;
    listed(&rig, &id, 2).await;
    claude.note(asks("c1", "confirm", "Bash: npm test")).await;
    types(&mai, "1").await;
    claude
        .note(json!({"event": "PostToolUse", "call": "c1", "reason": "confirm"}))
        .await;
    claude.note(asks("q1", "question", "Which colour?")).await;
    types(&host, "\r").await;
    let answer = json!({"event": "PostToolUse", "call": "q1", "reason": "question",
                        "answers": [["Which colour?", "Red"]]});
    claude.note(answer).await;
    claude.note(asks("c2", "confirm", "Bash: npm i")).await;
    types(&mai, "\r").await;
    claude.note(json!({"event": "Stop"})).await;
    sessions.share_by(&id, true, &host);
    let expected = [
        "Mai: joined ",
        "Mai: message go",
        "Mai: allowed Bash: npm test",
        "local: answer Red (Which colour?)",
        "Mai: denied Bash: npm i",
    ];
    let list = listed(&rig, &id, expected.len()).await;
    assert_eq!(told(&list), expected);
    let (message, answer) = (&list[1], &list[3]);
    assert_eq!(message.prompt_id.as_deref(), Some("p1"));
    assert_eq!(answer.prompt_id.as_deref(), Some("p1"));
    let from_host = |entry: &Activity| entry.who.as_ref().unwrap().from_host;
    assert!(from_host(answer) && !from_host(message));
    assert_eq!(answer.session_name, "go");

    // Everybody who looks hears of each entry once.
    let mut heard: Vec<String> = lock(&rig.host.activity)
        .iter()
        .map(|entry| entry.id.clone())
        .collect();
    let mut ids: Vec<String> = list.iter().map(|entry| entry.id.clone()).collect();
    heard.sort_unstable();
    ids.sort_unstable();
    assert_eq!(heard, ids);

    // A page at a time, and nothing for a session that is private.
    let newest = sessions
        .list_activity(&id, false, None, Some(2), true)
        .await;
    let newest = newest.unwrap();
    assert!(newest.more && told(&newest.entries) == expected[3..]);
    let before = Some(newest.entries[0].id.as_str());
    let older = sessions.list_activity(&id, true, before, None, true).await;
    let older = older.unwrap();
    assert!(!older.more && told(&older.entries) == expected[..3]);

    sessions.share_by(&id, false, &host);
    drop(mai_sees);
    let params = json!({"chat_session_id": id});
    let (out, _keep) = out_channel();
    let call = sessions.rpc("list_claude_session_activity", &params, &mai, &out, true);
    assert_eq!(call.await.unwrap().unwrap_err(), NOT_FOUND);
    sessions.stop_by(&id, host.clone()).await;
    // At the end everything is kept, also who left a moment ago.
    sessions.stop_all().await;
    let list = listed(&rig, &id, 8).await;
    let mut end = told(&list[5..]);
    end.sort_unstable();
    let ends = [
        "Mai: left ",
        "local: remote_off ",
        "local: session_stopped ",
    ];
    assert_eq!(end, ends);
}

#[tokio::test(flavor = "multi_thread")]
async fn who_comes_back_soon_was_never_away() {
    let (rig, id) = rig_with("", |_| {});
    for _ in 0..3 {
        let (mai, _sees) = enter(&rig, &id, "Mai").await;
        rig.sessions.leave(&id, &mai.id);
    }
    let list = listed(&rig, &id, 2).await;
    assert_eq!(told(&list), ["Mai: joined ", "Mai: left "]);
    let (_mai, _sees) = enter(&rig, &id, "Mai").await;
    let list = listed(&rig, &id, 3).await;
    assert_eq!(told(&list[2..]), ["Mai: joined "]);
}
