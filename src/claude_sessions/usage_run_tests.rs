//! A session that really runs, up to the figures of the dashboard.

use super::history_tests::{Claude, enter, rig_with};
use super::*;
use crate::metrics::{MetricsRange, dashboard_metrics_in_range};
use crate::model::DashboardMetrics;
use serde_json::{Value, json};
use std::io::Write;

fn figures(rig: &Rig) -> DashboardMetrics {
    dashboard_metrics_in_range(&rig.file("test.db"), Some(MetricsRange::SevenDays)).unwrap()
}

fn write(path: &Path, id: &str, output: u64) {
    let line = json!({
        "type": "assistant",
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "message": {"id": id, "model": "claude-opus-5-6",
                    "usage": {"input_tokens": 10, "output_tokens": output}},
    });
    let file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(path);
    writeln!(file.unwrap(), "{line}").unwrap();
}

#[tokio::test]
async fn a_running_session_reaches_the_dashboard() {
    let (rig, id) = rig_with("", |host| {
        let config = host.dir.join("config").into();
        host.env.push(("CLAUDE_CONFIG_DIR".into(), config));
    });
    let folder = rig.file("config/projects/-w");
    std::fs::create_dir_all(&folder).unwrap();
    let transcript = folder.join("c1.jsonl");
    let note = |event: &str, more: Value| {
        let mut note = json!({"event": event, "claude_session_id": "c1",
                              "transcript_path": transcript});
        let more = more.as_object().unwrap().clone();
        note.as_object_mut().unwrap().extend(more);
        note
    };
    let _mai = enter(&rig, &id, "Mai").await;
    let claude = Claude::of(&rig).await;
    claude.note(note("SessionStart", json!({}))).await;
    until("it is active", || figures(&rig).active_sessions == 1).await;
    let prompt = json!({"prompt": "hello"});
    claude.note(note("UserPromptSubmit", prompt)).await;
    write(&transcript, "m1", 5);
    claude.note(note("Stop", json!({"subagent": true}))).await;
    claude.note(note("Stop", json!({}))).await;
    let output = || figures(&rig).total_output_tokens_30d;
    until("the turn counts", || output() == 5).await;
    // The end of the answer comes a moment after the hook.
    write(&transcript, "m1", 20);
    until("its end counts", || output() == 20).await;
    assert!(figures(&rig).cost_30d_usd > 0.0);
    until("nothing works while it is idle", || {
        !rig.sessions.usage.is_working()
    })
    .await;

    rig.sessions.stop_all().await;
    let figures = figures(&rig);
    assert_eq!((figures.sessions_today, figures.active_sessions), (1, 0));
    assert_eq!(figures.success_rate_30d, 1.0);
}

#[tokio::test]
async fn a_process_that_never_came_is_no_session() {
    let (rig, id) = rig_with("", |host| host.program = "/nowhere/claude");
    let (out, _seen) = out_channel();
    let viewer = Viewer::new("Mai", "Mai", "BA");
    let db = rig.host.open_db().unwrap();
    db.save_chat_session_state(&id, "c1", 0).unwrap();
    assert!(rig.sessions.open(&id, viewer, 100, 30, out).await.is_err());
    rig.sessions.stop_all().await;
    assert_eq!(figures(&rig).sessions_today, 0);
    assert!(db.open_claude_runs().unwrap().is_empty());
}
