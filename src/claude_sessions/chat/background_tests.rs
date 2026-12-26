//! Lines as Claude Code 2.1.354 writes them.

use super::super::transcript_tests::{Talk, answer, result, tool, user};
use super::*;
use serde_json::json;

/// The time of the line that `Talk` writes as number `n`.
fn at(n: i64) -> i64 {
    millis("2026-12-24T10:00:00.500Z") + n * 1000
}

fn calls(talk: &mut Talk, call: &str, name: &str, input: Value, said: Value) {
    talk.add(answer(call, tool(call, name, input)));
    let mut done = result(call, "ok");
    done["toolUseResult"] = said;
    talk.add(done);
}

fn starts(talk: &mut Talk, call: &str, id: &str) {
    let input = json!({"command": "make test\nmore", "run_in_background": true});
    calls(talk, call, "Bash", input, json!({"backgroundTaskId": id}));
}

fn note(id: &str, call: &str, status: &str) -> String {
    format!(
        "<task-notification>\n<task-id>{id}</task-id>\n<tool-use-id>{call}</tool-use-id>\n\
         <output-file>/x</output-file>\n<status>{status}</status>\n\
         <summary>It said <status>failed</status></summary>\n</task-notification>"
    )
}

fn queued(talk: &Talk, second: u32, content: &str) {
    let line = json!({
        "type": "queue-operation", "operation": "enqueue",
        "timestamp": format!("2026-12-24T10:00:{second:02}.500Z"), "content": content,
    });
    talk.raw(format!("{line}\n").as_bytes());
}

fn background(talk: &Talk) -> Background {
    Background::new(talk.shown(), Some(Path::new("/work/tree")))
}

fn overview(talk: &Talk, since_ms: i64) -> Overview {
    let mut background = background(talk);
    background.look(since_ms, None).unwrap();
    background.overview()
}

fn short(overview: &Overview) -> Vec<(&str, TaskStatus)> {
    let tasks = overview.tasks.iter();
    tasks.map(|task| (task.id.as_str(), task.status)).collect()
}

use TaskStatus::{Completed, Failed, Running, Stopped};

#[test]
fn a_task_is_there_from_its_start_to_its_end() {
    let mut talk = Talk::new();
    talk.asks("Go");
    let mut looks = background(&talk);
    assert_eq!(looks.look(0, None), Ok(false));
    starts(&mut talk, "t1", "b1");
    let input = json!({"description": "Read the docs", "prompt": "Secret"});
    let said = json!({"isAsync": true, "status": "async_launched", "agentId": "a1"});
    calls(&mut talk, "t2", "Agent", input, said);
    // One that Claude waited for is no background task.
    let said = json!({"status": "completed", "agentId": "a2"});
    calls(&mut talk, "t3", "Agent", json!({"description": "x"}), said);
    assert_eq!(looks.look(0, None), Ok(true));
    assert_eq!(looks.look(0, None), Ok(false), "only once");
    let now = looks.overview();
    assert_eq!(short(&now), [("b1", Running), ("a1", Running)]);
    let agent = &now.tasks[1];
    assert_eq!(
        (agent.kind, agent.title.as_str()),
        (TaskKind::Agent, "Read the docs")
    );
    assert_eq!((agent.started_ms, agent.ended_ms), (at(5), None));
    assert_eq!(
        (now.tasks[0].kind, now.tasks[0].title.as_str()),
        (TaskKind::Command, "make test")
    );
    let entry = agent.entry_id.as_deref().unwrap();
    assert!(entry.ends_with(".u4"), "{entry}");

    queued(&talk, 20, &note("a1", "t2", "completed"));
    // The same once more, for Claude.
    talk.add(user(json!(note("a1", "t2", "completed"))));
    queued(&talk, 21, &note("b1", "t1", "failed"));
    assert_eq!(looks.look(0, None), Ok(true));
    let now = looks.overview();
    assert_eq!(short(&now), [("a1", Completed), ("b1", Failed)]);
    assert_eq!((now.finished, now.failed), (2, 1));
    assert_eq!(now.tasks[0].ended_ms, Some(at(20)));
    assert_eq!(overview(&talk, 0), now, "the same from the start");
}

#[test]
fn an_agent_can_go_on_after_its_end() {
    let mut talk = Talk::new();
    talk.asks("Go");
    let said = json!({"isAsync": true, "agentId": "a1"});
    calls(&mut talk, "t1", "Agent", json!({"description": "x"}), said);
    queued(&talk, 10, &note("a1", "t1", "completed"));
    let said = json!({"success": true, "resumedAgentId": "a1"});
    calls(&mut talk, "t2", "SendMessage", json!({"to": "a1"}), said);
    // Late, about the first time.
    talk.add(user(json!(note("a1", "t1", "completed"))));
    assert_eq!(short(&overview(&talk, 0)), [("a1", Running)]);
    queued(&talk, 30, &note("a1", "t2", "completed"));
    let now = overview(&talk, 0);
    assert_eq!((short(&now), now.finished), (vec![("a1", Completed)], 1));
}

#[test]
fn a_task_that_somebody_ended_is_stopped() {
    let mut talk = Talk::new();
    talk.asks("Go");
    for (call, id) in [("t1", "b1"), ("t2", "b2"), ("t3", "b3")] {
        starts(&mut talk, call, id);
    }
    let said = json!({"message": "Successfully stopped", "task_id": "b1"});
    calls(&mut talk, "t4", "TaskStop", json!({"task_id": "b1"}), said);
    queued(&talk, 30, &note("b2", "t2", "killed"));
    assert_eq!(
        short(&overview(&talk, 0)),
        [("b1", Stopped), ("b2", Stopped), ("b3", Running)]
    );
    // Then its process went away.
    let now = overview(&talk, i64::MAX);
    assert_eq!((now.finished, now.failed), (3, 0));
    let last = now.tasks.iter().find(|task| task.id == "b3").unwrap();
    assert_eq!((last.status, last.ended_ms), (Stopped, Some(at(30))));
}

#[test]
fn what_an_earlier_process_left_does_not_run() {
    let mut talk = Talk::new();
    talk.asks("Go");
    starts(&mut talk, "t1", "b1");
    let mut looks = background(&talk);
    looks.look(0, None).unwrap();
    let since = at(3) + 200;
    assert_eq!(looks.look(since, None), Ok(true));
    assert_eq!(looks.look(since, None), Ok(false));
    talk.asks("Again");
    starts(&mut talk, "t2", "b2");
    looks.look(since, None).unwrap();
    let now = looks.overview();
    assert_eq!(short(&now), [("b1", Stopped), ("b2", Running)]);
    assert_eq!(now.tasks[0].ended_ms, Some(at(3)));
    assert_eq!(overview(&talk, since), now);
}

#[test]
fn only_claude_code_says_that_a_task_ended() {
    let mut talk = Talk::new();
    talk.asks("Go");
    starts(&mut talk, "t1", "b1");
    talk.says(&note("b1", "t1", "completed"));
    let mut typed = user(json!(note("b1", "t1", "completed")));
    typed["origin"] = json!({"kind": "human"});
    talk.add(typed);
    talk.add(result("t9", &note("b1", "t1", "completed")));
    queued(
        &talk,
        9,
        &format!("Look: {}", note("b1", "t1", "completed")),
    );
    queued(
        &talk,
        9,
        "<task-notification>\n<task-id>b1</task-id> still going",
    );
    assert_eq!(short(&overview(&talk, 0)), [("b1", Running)]);
}

#[test]
fn changed_files_of_the_folder_are_listed_once() {
    let mut talk = Talk::new();
    talk.asks("Go");
    let mut edit = |name: &str, key: &str, path: &str, said: Value| {
        calls(&mut talk, path, name, json!({ key: path }), said);
    };
    let done = || json!({"filePath": "x"});
    edit("Write", "file_path", "/work/tree/a.rs", done());
    edit("Edit", "file_path", "/work/tree/src/b.rs", done());
    edit(
        "NotebookEdit",
        "notebook_path",
        "/work/tree/n.ipynb",
        done(),
    );
    edit("Edit", "file_path", "/work/tree/a.rs", done());
    edit("Write", "file_path", "/work/treehouse/c.rs", done());
    edit("Write", "file_path", "/work/tree/../d.rs", done());
    edit("Read", "file_path", "/work/tree/e.rs", done());
    talk.add(answer(
        "f",
        tool("f", "Edit", json!({"file_path": "/work/tree/f.rs"})),
    ));
    let mut failed = result("f", "Error");
    failed["message"]["content"][0]["is_error"] = json!(true);
    talk.add(failed);
    let now = overview(&talk, 0);
    let files: Vec<_> = now
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.at_ms))
        .collect();
    assert_eq!(
        files,
        [
            ("/work/tree/a.rs", at(9)),
            ("/work/tree/n.ipynb", at(7)),
            ("/work/tree/src/b.rs", at(5)),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_folder_behind_a_link_is_the_same_folder() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap().join("real");
    std::fs::create_dir(&real).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let folder = Folder::new(&link);
    let file = folder.file(real.join("a").to_str().unwrap()).unwrap();
    assert_eq!(Path::new(&file), link.join("a"));
    assert_eq!(folder.file("src/a").as_deref(), link.join("src/a").to_str());
    assert_eq!(folder.file(real.to_str().unwrap()), None);
    assert_eq!(Folder::default().file("/a"), None);
}

#[test]
fn what_was_rewound_did_not_happen() {
    let mut talk = Talk::new();
    talk.asks("Go");
    let kept = talk.says("Yes");
    talk.asks("Change it");
    calls(
        &mut talk,
        "t1",
        "Write",
        json!({"file_path": "/work/tree/a"}),
        json!({}),
    );
    starts(&mut talk, "t2", "b1");
    let mut looks = background(&talk);
    looks.look(0, None).unwrap();
    assert_eq!(
        (looks.overview().tasks.len(), looks.overview().files.len()),
        (1, 1)
    );
    talk.after(Some(kept), user(json!("Something else")));
    assert_eq!(looks.look(0, None), Ok(true));
    assert_eq!(looks.overview(), Overview::default());
}

#[test]
fn a_long_list_has_all_that_run_and_the_last_that_ended() {
    let mut talk = Talk::new();
    talk.asks("Go");
    for n in 0..30 {
        let (call, id) = (format!("t{n}"), format!("b{n}"));
        starts(&mut talk, &call, &id);
        if n > 0 {
            talk.add(user(json!(note(&id, &call, "completed"))));
        }
    }
    let now = overview(&talk, 0);
    assert_eq!((now.tasks.len(), now.finished), (21, 29));
    assert_eq!(now.tasks[0].id, "b10");
    assert_eq!(short(&now)[20], ("b0", Running));
}

#[test]
fn another_file_is_read_from_its_start() {
    let mut talk = Talk::new();
    talk.asks("Go");
    let mut looks = background(&talk);
    looks.look(0, None).unwrap();
    std::fs::write(&talk.path, "{}\n".repeat(200)).unwrap();
    assert!(looks.look(0, None).is_err());
}

fn helper(talk: &mut Talk, call: &str, name: &str) {
    let input = json!({"description": "Print forms", "prompt": "Secret", "name": name});
    let said = json!({
        "status": "teammate_spawned", "agentId": format!("a{name}-f51796b8"), "name": name,
        "teammate_id": format!("{name}@session-d4ce1ff7"), "tmux_session_name": "in-process",
    });
    calls(talk, call, "Agent", input, said);
}

/// The turn of a helper ended in that second. Claude hears of it now.
fn is_idle(talk: &mut Talk, name: &str, second: u32, reason: &str) {
    let note = json!({
        "type": "idle_notification", "from": name, "idleReason": reason,
        "timestamp": format!("2026-12-24T10:00:{second:02}.500Z"), "result": "</b> Done > all",
    });
    let text = format!(
        "Another Claude session sent a message:\n<teammate-message teammate_id=\"{name}\" \
         color=\"blue\">\n{note}\n</teammate-message>\n\nThis came from another session."
    );
    talk.add(user(json!(text)));
}

fn writes_to(talk: &mut Talk, call: &str, name: &str) {
    let said = json!({"success": true, "routing": {"target": format!("@{name}")}});
    calls(
        talk,
        call,
        "SendMessage",
        json!({"to": name, "message": "More"}),
        said,
    );
}

/// Claude's helpers with a name: `teammate_spawned`, not `async_launched`.
#[test]
fn helpers_with_a_name_are_tasks() {
    let mut talk = Talk::new();
    talk.asks("Go");
    helper(&mut talk, "t1", "s1-forms");
    helper(&mut talk, "t2", "s2-shifts");
    let now = overview(&talk, 0);
    let (one, two) = ("as1-forms-f51796b8", "as2-shifts-f51796b8");
    assert_eq!(short(&now), [(one, Running), (two, Running)]);
    assert_eq!(now.tasks[0].title, "s1-forms: Print forms");
    assert_eq!(now.tasks[0].kind, TaskKind::Agent);

    is_idle(&mut talk, "s1-forms", 9, "available");
    let now = overview(&talk, 0);
    assert_eq!(short(&now), [(one, Completed), (two, Running)]);
    assert_eq!(now.tasks[0].ended_ms, Some(at(9)));

    is_idle(&mut talk, "s2-shifts", 10, "failed");
    assert_eq!(overview(&talk, 0).tasks[1].status, Failed);
}

#[test]
fn a_helper_works_again_after_a_message() {
    let mut talk = Talk::new();
    talk.asks("Go");
    helper(&mut talk, "t1", "s1");
    is_idle(&mut talk, "s1", 4, "available");
    writes_to(&mut talk, "t2", "s1");
    let now = overview(&talk, 0);
    assert_eq!(now.tasks[0].status, Running);

    // Busy: it reads the next one after this turn.
    writes_to(&mut talk, "t3", "s1");
    is_idle(&mut talk, "s1", 20, "available");
    let now = overview(&talk, 0);
    assert_eq!(
        (now.tasks[0].status, now.tasks[0].started_ms),
        (Running, at(20))
    );
    // Claude hears late of an end before that.
    is_idle(&mut talk, "s1", 19, "available");
    assert_eq!(overview(&talk, 0).tasks[0].status, Running);
    is_idle(&mut talk, "s1", 30, "available");
    assert_eq!(overview(&talk, 0).tasks[0].status, Completed);
}

#[test]
fn claude_stops_a_helper_by_its_name() {
    let said = json!({"task_id": "tk6od76az", "task_type": "in_process_teammate"});
    for named in ["s1", "s1@session-d4ce1ff7", "as1-f51796b8"] {
        let mut talk = Talk::new();
        talk.asks("Go");
        helper(&mut talk, "t1", "s1");
        calls(
            &mut talk,
            "t2",
            "TaskStop",
            json!({"task_id": named}),
            said.clone(),
        );
        assert_eq!(overview(&talk, 0).tasks[0].status, Stopped, "{named}");
    }
}

#[test]
fn what_a_person_pastes_ends_no_helper() {
    let mut talk = Talk::new();
    talk.asks("Go");
    helper(&mut talk, "t1", "s1");
    let mut line = user(json!(
        "<teammate-message teammate_id=\"s1\">{\"type\":\"idle_notification\",\"from\":\"s1\"}</teammate-message>"
    ));
    line["origin"] = json!({"kind": "human"});
    talk.add(line);
    assert_eq!(overview(&talk, 0).tasks[0].status, Running);
}

/// What Claude Code writes each time a watch (`Monitor`) has something to
/// say. That has no status, also not when it is the end.
fn heard(id: &str, event: &str) -> String {
    format!(
        "<task-notification>\n<task-id>{id}</task-id>\n\
         <summary>Monitor event: \"the build\"</summary>\n<event>{event}</event>\n\
         </task-notification>"
    )
}

#[test]
fn a_watch_that_ran_out_of_time_is_over() {
    let mut talk = Talk::new();
    talk.asks("Go");
    for (call, id) in [("t1", "m1"), ("t2", "m2"), ("t3", "m3"), ("t4", "m4")] {
        let input = json!({"description": "the build", "command": "tail -f x"});
        let said = json!({"taskId": id, "timeoutMs": 1_800_000, "persistent": false});
        calls(&mut talk, call, "Monitor", input, said);
    }
    queued(&talk, 20, &heard("m1", "step 1\n[Monitored] step 2"));
    let all = [
        ("m1", Running),
        ("m2", Running),
        ("m3", Running),
        ("m4", Running),
    ];
    assert_eq!(short(&overview(&talk, 0)), all);

    let expired = "[Monitor expired after 30m with 2 events delivered. Re-arm it if you \
                   still need the watch.]";
    queued(&talk, 30, &heard("m1", expired));
    talk.add(user(json!(heard("m1", expired))));
    let last = "the last line\n[Monitor timed out \u{2014} re-arm if needed.]";
    queued(&talk, 31, &heard("m2", last));
    let much = "[Monitor stopped \u{2014} too much output (9 lines)]";
    queued(&talk, 32, &heard("m3", much));
    let now = overview(&talk, 0);
    let left = [
        ("m1", Stopped),
        ("m2", Stopped),
        ("m3", Stopped),
        ("m4", Running),
    ];
    assert_eq!(short(&now), left);
    assert_eq!(now.tasks[0].ended_ms, Some(at(30)));
    assert_eq!((now.finished, now.failed), (3, 0));
}

/// As after a restart: "3 background tasks didn't finish".
#[test]
fn one_note_ends_several_tasks() {
    let mut talk = Talk::new();
    talk.asks("Go");
    for (call, id) in [("t1", "b1"), ("t2", "b2"), ("t3", "b3")] {
        starts(&mut talk, call, id);
    }
    let note = "<task-notification>\n<task-id>b1</task-id>\n<task-id>b3</task-id>\n\
                <task-id>__orphan_summary__:shell</task-id>\n<status>stopped</status>\n\
                <summary>2 tasks: <task-id>b2</task-id></summary>\n</task-notification>";
    queued(&talk, 30, note);
    let left = [("b1", Stopped), ("b3", Stopped), ("b2", Running)];
    assert_eq!(short(&overview(&talk, 0)), left);
}

/// What Claude says that it has running, at the end of a turn.
fn told(at_ms: i64, ids: &[&str]) -> Option<Told> {
    let ids = ids.iter().map(ToString::to_string).collect();
    Some(Told { at_ms, ids })
}

#[test]
fn what_claude_does_not_list_any_more_is_over() {
    let mut talk = Talk::new();
    talk.asks("Go");
    starts(&mut talk, "t1", "b1");
    starts(&mut talk, "t2", "b2");
    helper(&mut talk, "t3", "s1");
    let mut looks = background(&talk);
    looks.look(0, None).unwrap();
    let mut now = |told: Option<Told>| {
        looks.look(0, told).unwrap();
        let now = looks.overview();
        now.tasks.iter().map(|task| task.status).collect::<Vec<_>>()
    };
    // What ended is above what runs. A helper with a name rests between two
    // turns, and has a note of its own.
    assert_eq!(now(told(at(20), &["b1", "b2"])), [Running; 3]);
    assert_eq!(now(told(at(20), &["b2"])), [Stopped, Running, Running]);
    assert_eq!(now(told(at(20), &[])), [Stopped, Stopped, Running]);
    // Ids of another kind say nothing about these.
    assert_eq!(now(told(at(20), &["x9"])), [Running; 3]);
    // This list is from before they began.
    assert_eq!(now(told(at(1), &[])), [Running; 3]);
    assert_eq!(now(None), [Running; 3]);
}

#[test]
fn a_list_is_news_once_and_the_note_still_counts() {
    let mut talk = Talk::new();
    talk.asks("Go");
    starts(&mut talk, "t1", "b1");
    let mut looks = background(&talk);
    looks.look(0, None).unwrap();
    assert_eq!(looks.look(0, told(at(20), &[])), Ok(true));
    assert_eq!(looks.look(0, told(at(20), &[])), Ok(false));
    let over = looks.overview();
    assert_eq!((short(&over), over.finished), (vec![("b1", Stopped)], 1));
    assert_eq!(over.tasks[0].ended_ms, Some(at(20)));

    queued(&talk, 25, &note("b1", "t1", "failed"));
    starts(&mut talk, "t2", "b2");
    looks.look(0, told(at(5), &[])).unwrap();
    let now = looks.overview();
    assert_eq!(short(&now), [("b1", Failed), ("b2", Running)]);
    assert_eq!(now.tasks[0].ended_ms, Some(at(25)));
}
