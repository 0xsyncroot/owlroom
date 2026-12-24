//! Notes and transcripts in, figures of the dashboard out.

use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

use chrono::TimeDelta;
use serde_json::{Value, json};

use super::super::NativeCommand;
use super::*;
use crate::db::test_support::{make_chat_msg, make_repo, make_workspace};
use crate::metrics::{
    MetricsRange, WorkspaceUsageTotals, analytics_metrics, dashboard_metrics_in_range,
    metric_detail, workspace_metrics_batch, workspace_usage_totals,
};
use crate::model::usage_breakdown::UsageRange;
use crate::model::{ChatRole, DashboardMetrics, MetricKind, MetricSplit};
use crate::usage::turn_usage_metrics::usage_breakdown;

const MODEL: &str = "claude-opus-5-6";

struct Host(PathBuf);

#[async_trait::async_trait]
impl ClaudeHost for Host {
    async fn prepare(&self, _: &str, _: Option<&str>) -> Result<(String, NativeCommand), String> {
        Err("no process here".to_string())
    }

    fn changed(&self, _: &crate::claude_sessions::LiveSession) {}

    fn open_db(&self) -> Result<Database, String> {
        Database::open(&self.0).map_err(|e| e.to_string())
    }
}

/// An app with a database and Claude's folder.
struct App {
    dir: tempfile::TempDir,
    host: Host,
    db: Database,
    id: String,
    runs: HashMap<u64, Run>,
    runtime: tokio::runtime::Runtime,
}

fn ago(minutes: i64) -> chrono::DateTime<Utc> {
    Utc::now() - TimeDelta::minutes(minutes)
}

/// A line of an answer.
fn line(id: &str, minutes_ago: i64, output: u64) -> Value {
    json!({
        "type": "assistant",
        "timestamp": ago(minutes_ago).to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        "requestId": format!("req_{id}"),
        "message": {
            "id": id,
            "model": MODEL,
            "content": [{"type": "text", "text": "secret words"}],
            "usage": {
                "input_tokens": 100,
                "output_tokens": output,
                "cache_read_input_tokens": 1_000,
                "cache_creation_input_tokens": 300,
                "cache_creation": {
                    "ephemeral_5m_input_tokens": 100,
                    "ephemeral_1h_input_tokens": 200,
                },
                "speed": "standard",
                "inference_geo": "global",
            },
        },
    })
}

/// What one [`line`] costs with Opus 5.6.
fn cost(output: u64) -> f64 {
    let tokens = 100.0 * 4.0 + output as f64 * 20.0 + 1_000.0 * 0.2 + 100.0 * 5.0 + 200.0 * 8.0;
    tokens / 1e6
}

fn assert_near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
}

impl App {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("config/projects/-w")).unwrap();
        let path = dir.path().join("test.db");
        let db = Database::open(&path).unwrap();
        db.insert_repository(&make_repo("r1", "/tmp/r1", "r1"))
            .unwrap();
        db.insert_workspace(&make_workspace("w1", "r1", "one"))
            .unwrap();
        let mut app = Self {
            dir,
            host: Host(path),
            db,
            id: String::new(),
            runs: HashMap::new(),
            runtime: tokio::runtime::Runtime::new().unwrap(),
        };
        app.id = app.session("w1", "a");
        app
    }

    /// A day old, with its conversation saved.
    fn session(&self, workspace: &str, claude_id: &str) -> String {
        let id = self.db.create_chat_session(workspace).unwrap().id;
        let path = self.transcript(claude_id);
        let path = path.to_string_lossy();
        self.db
            .save_claude_transcript(&id, claude_id, &path)
            .unwrap();
        self.db.save_chat_session_state(&id, claude_id, 0).unwrap();
        self.sql(&format!(
            "UPDATE chat_sessions SET created_at = datetime('now', '-1 day') WHERE id = '{id}'"
        ));
        id
    }

    fn transcript(&self, claude_id: &str) -> PathBuf {
        let folder = self.dir.path().join("config/projects/-w");
        folder.join(format!("{claude_id}.jsonl"))
    }

    fn sql(&self, sql: &str) {
        self.db.conn().execute_batch(sql).unwrap();
    }

    fn number(&self, sql: &str) -> i64 {
        self.db.conn().query_row(sql, [], |row| row.get(0)).unwrap()
    }

    fn write(&self, claude_id: &str, lines: &[Value]) {
        let lines: String = lines.iter().map(|line| format!("{line}\n")).collect();
        self.write_raw(&self.transcript(claude_id), &lines);
    }

    fn write_raw(&self, path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = std::fs::File::options()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn note(&mut self, note: Note) {
        take(&mut self.runs, &self.host, &self.db, note).unwrap();
    }

    fn began(&mut self, pty_id: u64, id: &str) {
        let folder = self.dir.path().join("work").to_string_lossy().into_owned();
        self.note(Note::Began {
            pty_id,
            id: id.to_string(),
            folder,
            runtime: Some(self.runtime.handle().clone()),
            at: now(),
        });
    }

    fn heard(&mut self, pty_id: u64, claude_id: &str, what: What) {
        self.note(Note::Heard {
            pty_id,
            claude_id: claude_id.to_string(),
            transcript: None,
            what,
            at: now(),
        });
    }

    fn turn(&mut self, pty_id: u64, claude_id: &str, lines: &[Value]) {
        self.heard(pty_id, claude_id, What::TurnBegan { by_a_person: true });
        self.write(claude_id, lines);
        self.heard(pty_id, claude_id, What::TurnOver(EndReason::Completed));
    }

    fn ended(&mut self, pty_id: u64) {
        self.note(Note::Ended { pty_id, at: now() });
    }

    fn figures(&self) -> DashboardMetrics {
        dashboard_metrics_in_range(&self.host.0, Some(MetricsRange::SevenDays)).unwrap()
    }

    fn totals(&self, range: Option<MetricsRange>) -> WorkspaceUsageTotals {
        let ids = ["w1".to_string()];
        let mut totals = workspace_usage_totals(&self.host.0, &ids, range).unwrap();
        totals.remove("w1").unwrap()
    }
}

#[test]
fn a_turn_is_in_every_figure_of_the_dashboard() {
    let mut app = App::new();
    let id = app.id.clone();
    app.began(1, &id);
    assert_eq!(app.figures().active_sessions, 1);
    let user = json!({"type": "user", "message": {"content": "\"assistant\" \"usage\""}});
    let mut synthetic = line("m0", 1, 9);
    synthetic["message"]["model"] = json!("<synthetic>");
    app.turn(
        1,
        "a",
        &[user, synthetic, line("m1", 2, 50), line("m2", 1, 70)],
    );

    let figures = app.figures();
    assert_eq!((figures.sessions_today, figures.active_sessions), (1, 1));
    assert_eq!(figures.total_input_tokens_30d, 200);
    assert_eq!(figures.total_output_tokens_30d, 120);
    assert_near(figures.cost_30d_usd, cost(50) + cost(70));
    assert!((figures.cache_hit_rate_30d - 1_000.0 / 1_400.0).abs() < 1e-6);
    assert_eq!(figures.tokens_daily_30d.iter().sum::<u64>(), 320);
    assert_near(figures.cost_daily_30d.iter().sum(), cost(50) + cost(70));
    for range in [None, Some(MetricsRange::SevenDays)] {
        let totals = app.totals(range);
        assert_eq!(totals.total_tokens, 320);
        assert_near(totals.cost_usd, cost(50) + cost(70));
    }
    assert_eq!(app.totals(Some(MetricsRange::SevenDays)).chat_count, 1);
    let batch = workspace_metrics_batch(&app.host.0, &["w1".to_string()]).unwrap();
    assert_eq!(batch["w1"].total_output_tokens, 120);
    assert_eq!(batch["w1"].latest_session_turns, 1);
    let leader = &analytics_metrics(&app.host.0).unwrap().repo_leaderboard[0];
    assert_eq!((leader.sessions, leader.total_input_tokens), (1, 200));
    assert_near(leader.total_cost_usd, cost(50) + cost(70));

    app.ended(1);
    let figures = app.figures();
    assert_eq!((figures.sessions_today, figures.active_sessions), (1, 0));
    assert_eq!(figures.success_rate_30d, 1.0);
}

#[test]
fn a_message_counts_once_with_its_last_usage() {
    let mut app = App::new();
    let id = app.id.clone();
    app.began(1, &id);
    // One line for each part of the answer, and more of it later.
    app.turn(
        1,
        "a",
        &[line("m1", 1, 1), line("m1", 1, 1), line("m1", 1, 40)],
    );
    assert_eq!(app.figures().total_output_tokens_30d, 40);
    app.turn(1, "a", &[line("m1", 1, 90), line("m2", 1, 5)]);
    let figures = app.figures();
    assert_eq!(figures.total_output_tokens_30d, 95);
    assert_eq!(figures.total_input_tokens_30d, 200);
    assert_near(figures.cost_30d_usd, cost(90) + cost(5));
    // A line that comes late doesn't shrink it.
    app.turn(1, "a", &[line("m1", 1, 3)]);
    assert_eq!(app.figures().total_output_tokens_30d, 95);
}

#[test]
fn the_models_have_their_turns_and_tokens() {
    let mut app = App::new();
    let id = app.id.clone();
    let prompt = |id: &str| json!({"type": "user", "promptId": id, "message": {}});
    let other = |id: &str, output| {
        let mut line = line(id, 1, output);
        line["message"]["model"] = json!("some-local-model");
        line
    };
    app.began(1, &id);
    let mut queued = prompt("p9");
    queued["promptSource"] = json!("queued");
    let first = [
        prompt("p1"),
        line("m1", 1, 5),
        queued,
        line("m2", 1, 5),
        other("m3", 7),
    ];
    app.turn(1, "a", &first);
    // Its end comes after the hook, and is read by itself.
    app.turn(1, "a", &[line("m2", 1, 6), line("m4", 1, 1)]);
    app.turn(1, "a", &[prompt("p2"), line("m5", 1, 1)]);
    let rows = usage_breakdown(&app.host.0, UsageRange::Day).unwrap().rows;
    assert_eq!(rows.len(), 2);
    let (opus, local) = (&rows[0], &rows[1]);
    assert_eq!((opus.model.as_str(), opus.turns), (MODEL, 2));
    assert_eq!(opus.harness.as_deref(), Some("claude_code"));
    assert_eq!((opus.input_tokens, opus.output_tokens), (400, 13));
    assert_near(opus.cost.unwrap(), cost(5) + cost(6) + 2.0 * cost(1));
    assert_near(opus.estimated_cost, opus.cost.unwrap());
    assert_eq!((opus.estimated_turns, opus.unpriced_turns), (2, 0));
    assert_eq!((local.turns, local.output_tokens), (1, 7));
    assert_eq!((local.cost, local.unpriced_turns), (None, 1));

    let (sessions, by) = (MetricKind::Sessions, MetricSplit::Model);
    let range = Some(MetricsRange::SevenDays);
    let detail = metric_detail(&app.host.0, sessions, range, Some(by)).unwrap();
    assert!(format!("{detail:?}").contains(MODEL), "{detail:?}");
}

#[test]
fn copies_of_a_conversation_count_nothing() {
    let mut app = App::new();
    let (id, old) = (app.id.clone(), line("m1", 5, 50));
    app.began(1, &id);
    app.turn(1, "a", std::slice::from_ref(&old));
    // A fork has all of it in a file of its own. The original goes on.
    let fork = app.session("w1", "b");
    app.began(2, &fork);
    app.turn(2, "b", &[old.clone(), line("m2", 1, 7)]);
    app.turn(1, "a", &[line("m3", 1, 9)]);
    assert_eq!(app.figures().total_output_tokens_30d, 66);
    let of = |id: &str| {
        app.number(&format!(
            "SELECT SUM(output_tokens) FROM claude_message_usage WHERE chat_session_id = '{id}'"
        ))
    };
    assert_eq!((of(&id), of(&fork)), (59, 7));

    // What was said before the session was there is not its own.
    let new = app.session("w1", "c");
    app.sql(&format!(
        "UPDATE chat_sessions SET created_at = datetime('now', '-10 minutes') WHERE id = '{new}'"
    ));
    app.began(3, &new);
    app.turn(3, "c", &[line("m8", 30, 1_000), line("m9", 1, 1)]);
    assert_eq!(app.figures().total_output_tokens_30d, 67);
}

#[test]
fn what_the_other_engine_counted_is_not_counted_again() {
    let mut app = App::new();
    let id = app.id.clone();
    let mut message = make_chat_msg(&app.db, "c1", "w1", ChatRole::Assistant, "hi");
    message.chat_session_id = id.clone();
    (message.output_tokens, message.cost_usd) = (Some(50), Some(1.0));
    app.db.insert_chat_message(&message).unwrap();
    app.sql("UPDATE chat_messages SET created_at = datetime('now', '-10 minutes')");
    app.began(1, &id);
    app.turn(1, "a", &[line("m1", 11, 50), line("m2", 1, 7)]);
    let figures = app.figures();
    assert_eq!(figures.total_output_tokens_30d, 57);
    assert_near(figures.cost_30d_usd, 1.0 + cost(7));
}

#[test]
fn reading_goes_on_where_it_stopped() {
    let mut app = App::new();
    let id = app.id.clone();
    app.began(1, &id);
    // More than one slice.
    let many: Vec<_> = (0..40).map(|n| line(&format!("m{n}"), 2, 1)).collect();
    app.turn(1, "a", &many);
    assert_eq!(app.figures().total_output_tokens_30d, 40);
    let path = app.transcript("a");
    let length = std::fs::metadata(&path).unwrap().len();
    let place = |app: &App| app.db.claude_usage_place(&path.to_string_lossy()).unwrap();
    assert_eq!(place(&app).offset, length);

    // What was read isn't looked at again, also not after a restart.
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[..100].fill(b'x');
    std::fs::write(&path, &bytes).unwrap();
    app.sql("DELETE FROM claude_message_usage");
    app.ended(1);
    app.began(2, &id);

    // Half a line waits for its other half.
    let whole = format!("{}\n", line("n1", 1, 8));
    let (one, other) = whole.split_at(whole.len() / 2);
    app.heard(2, "a", What::TurnBegan { by_a_person: true });
    app.write_raw(&path, one);
    app.heard(2, "a", What::TurnOver(EndReason::Completed));
    assert_eq!(app.figures().total_output_tokens_30d, 0);
    assert_eq!(place(&app).offset, length);
    app.write_raw(&path, other);
    app.ended(2);
    assert_eq!(app.figures().total_output_tokens_30d, 8);

    // Another file with this name is read from its beginning.
    std::fs::write(&path, format!("{}\n", line("o1", 1, 2))).unwrap();
    app.began(3, &id);
    app.ended(3);
    assert_eq!(app.figures().total_output_tokens_30d, 10);
}

#[test]
fn subagents_count_for_their_session() {
    let mut app = App::new();
    let id = app.id.clone();
    let folder = app.transcript("a").with_extension("").join("subagents");
    let lines = |id: &str| format!("{}\n", line(id, 1, 5));
    app.began(1, &id);
    app.write_raw(&folder.join("agent-1.jsonl"), &lines("s1"));
    app.write_raw(&folder.join("workflows/x/agent-2.jsonl"), &lines("s2"));
    app.write_raw(&folder.join("agent-1.meta.json"), &lines("s3"));
    // A link may lead anywhere.
    let outside = app.dir.path().join("outside.jsonl");
    app.write_raw(&outside, &lines("s4"));
    std::os::unix::fs::symlink(&outside, folder.join("agent-3.jsonl")).unwrap();
    app.turn(1, "a", &[line("m1", 1, 1)]);
    assert_eq!(app.figures().total_output_tokens_30d, 11);
    app.write_raw(&folder.join("agent-1.jsonl"), &lines("s5"));
    app.ended(1);
    assert_eq!(app.figures().total_output_tokens_30d, 16);
}

#[test]
fn a_model_without_a_price_has_tokens_but_no_cost() {
    let mut app = App::new();
    let id = app.id.clone();
    app.began(1, &id);
    let mut unknown = line("m1", 1, 50);
    unknown["message"]["model"] = json!("some-local-model");
    app.turn(1, "a", &[unknown, line("m2", 1, 10)]);
    assert_eq!(app.figures().total_output_tokens_30d, 60);
    assert_near(app.figures().cost_30d_usd, cost(10));
    let free = "SELECT COUNT(*) FROM claude_message_usage WHERE cost_usd IS NULL";
    assert_eq!(app.number(free), 1);
}

#[test]
fn success_is_how_the_last_turn_ended() {
    let mut app = App::new();
    let ended = |app: &App, claude_id: &str| {
        let end = app.db.get_agent_session_end(claude_id).unwrap();
        end.map(|(_, ok, reason)| (ok, reason.unwrap_or_default()))
    };
    let mut pty_id = 0;
    let mut run = |app: &mut App, claude_id: &str, whats: &[What]| {
        pty_id += 1;
        let id = app.session("w1", claude_id);
        app.began(pty_id, &id);
        for what in whats {
            app.heard(pty_id, claude_id, *what);
        }
        app.ended(pty_id);
        id
    };
    let begins = What::TurnBegan { by_a_person: true };
    let over = What::TurnOver;
    let done = over(EndReason::Completed);
    // Closed while Claude was idle: that is how all of them end.
    run(&mut app, "good", &[begins, done]);
    run(&mut app, "failed", &[begins, over(EndReason::Error)]);
    run(&mut app, "stopped", &[begins, over(EndReason::Stopped)]);
    run(&mut app, "cut", &[begins, done, begins]);
    let better = [begins, over(EndReason::Error), begins, done];
    let id = run(&mut app, "better", &better);
    let is = |ok, reason: &str| Some((ok, reason.to_string()));
    assert_eq!(ended(&app, "good"), is(true, "completed"));
    assert_eq!(ended(&app, "failed"), is(false, "error"));
    assert_eq!(ended(&app, "stopped"), is(false, "stopped"));
    assert_eq!(ended(&app, "cut"), is(false, "interrupted"));
    assert_eq!(ended(&app, "better"), is(true, "completed"));
    assert_eq!(app.figures().success_rate_30d, 0.4);
    let turns = "SELECT turn_count FROM agent_sessions WHERE id = 'better'";
    assert_eq!(app.number(turns), 2);

    // Nobody said anything: it was no session. One that was there before
    // stays as it was.
    run(&mut app, "empty", &[What::Conversation]);
    assert_eq!(ended(&app, "empty"), None);
    app.began(90, &id);
    assert_eq!(app.figures().active_sessions, 1);
    app.ended(90);
    assert_eq!(ended(&app, "better"), is(true, "completed"));
    assert_eq!(app.number(turns), 2);
}

#[test]
fn only_what_people_send_begins_a_turn() {
    let mut app = App::new();
    let id = app.id.clone();
    let turns = "SELECT turn_count FROM agent_sessions WHERE id = 'a'";
    app.began(1, &id);
    let person = What::TurnBegan { by_a_person: true };
    for what in [person, person, What::TurnOver(EndReason::Completed)] {
        app.heard(1, "a", what);
    }
    assert_eq!(app.number(turns), 1);
    app.heard(1, "a", What::TurnBegan { by_a_person: false });
    app.heard(1, "a", What::TurnOver(EndReason::Completed));
    assert_eq!(app.number(turns), 1);
}

#[test]
fn another_conversation_is_another_session() {
    let mut app = App::new();
    let id = app.id.clone();
    app.began(1, &id);
    app.turn(1, "a", &[line("m1", 1, 5)]);
    // `/clear`
    app.heard(1, "b", What::Conversation);
    assert_eq!(app.figures().active_sessions, 1);
    app.db.save_chat_session_state(&id, "b", 0).unwrap();
    let path = app.transcript("b").to_string_lossy().into_owned();
    app.db.save_claude_transcript(&id, "b", &path).unwrap();
    app.turn(1, "b", &[line("m2", 1, 6)]);
    let figures = app.figures();
    assert_eq!((figures.sessions_today, figures.active_sessions), (2, 1));
    assert_eq!(figures.total_output_tokens_30d, 11);

    // Two processes may have the same one.
    let other = app.session("w1", "b");
    app.began(2, &other);
    app.ended(1);
    assert_eq!(app.figures().active_sessions, 1);
    app.ended(2);
    assert_eq!(app.figures().active_sessions, 0);
}

#[test]
fn without_hooks_the_transcript_tells() {
    let mut app = App::new();
    let id = app.id.clone();
    app.began(1, &id);
    app.write("a", &[line("m1", 1, 5)]);
    app.ended(1);
    let figures = app.figures();
    assert_eq!((figures.sessions_today, figures.active_sessions), (1, 0));
    assert_eq!(figures.success_rate_30d, 1.0);
    assert_eq!(figures.total_output_tokens_30d, 5);
}

#[test]
fn a_deleted_workspace_keeps_its_figures() {
    let mut app = App::new();
    let id = app.id.clone();
    app.began(1, &id);
    app.turn(1, "a", &[line("m1", 1, 50)]);
    app.db.delete_workspace_with_summary("w1").unwrap();
    // Claude still wrote something before it was stopped.
    app.write("a", &[line("m2", 1, 7)]);
    app.ended(1);
    let figures = app.figures();
    assert_eq!((figures.sessions_today, figures.active_sessions), (1, 0));
    assert_eq!(figures.success_rate_30d, 1.0);
    assert_eq!(figures.total_output_tokens_30d, 57);
    assert_near(figures.cost_30d_usd, cost(50) + cost(7));
    assert_eq!(app.totals(None).total_tokens, 257);
    let leader = &analytics_metrics(&app.host.0).unwrap().repo_leaderboard[0];
    assert_eq!((leader.sessions, leader.total_output_tokens), (1, 57));
}

#[test]
fn nothing_stays_active_after_a_crash() {
    let mut app = App::new();
    let (idle, busy) = (app.id.clone(), app.session("w1", "b"));
    let unused = app.session("w1", "c");
    app.began(1, &idle);
    app.turn(1, "a", &[line("m1", 3, 5)]);
    app.began(2, &busy);
    app.heard(2, "b", What::TurnBegan { by_a_person: true });
    app.write("b", &[line("m2", 1, 6)]);
    app.began(3, &unused);
    app.sql("UPDATE agent_sessions SET last_message_at = datetime('now', '-3 minutes')");
    // The app's own engine has rows, too. They are none of our business.
    app.db.insert_agent_session("other", "w1", "r1").unwrap();
    assert_eq!(app.figures().active_sessions, 4);

    app.runs.clear();
    app.note(Note::AppBegan);
    let figures = app.figures();
    assert_eq!((figures.sessions_today, figures.active_sessions), (3, 1));
    assert_eq!(figures.success_rate_30d, 0.5);
    assert_eq!(figures.total_output_tokens_30d, 11);
    let end = app.db.get_agent_session_end("b").unwrap().unwrap();
    assert_eq!((end.1, end.2.as_deref()), (false, Some("interrupted")));
    let late = "SELECT COUNT(*) FROM agent_sessions WHERE ended_at > datetime('now', '-2 minutes')";
    assert_eq!(app.number(late), 0);

    // It goes on later, and is the same session.
    app.began(4, &busy);
    app.note(Note::AppBegan);
    assert_eq!(app.figures().active_sessions, 2);
    app.turn(4, "b", &[]);
    app.ended(4);
    assert_eq!(app.figures().sessions_today, 3);
    assert_eq!(app.figures().success_rate_30d, 1.0);
}

fn git(folder: &Path, args: &[&str], minutes_ago: i64) {
    #[allow(clippy::disallowed_methods)]
    let mut git = Command::new("git");
    let date = ago(minutes_ago).to_rfc3339();
    let done = git
        .current_dir(folder)
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
}

#[test]
fn commits_of_a_turn_count_once() {
    let mut app = App::new();
    let work = app.dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let commit = |name: &str, lines: usize, minutes_ago: i64| {
        std::fs::write(work.join(name), "x\n".repeat(lines)).unwrap();
        git(&work, &["add", "."], minutes_ago);
        git(&work, &["commit", "-qm", name], minutes_ago);
    };
    git(&work, &["init", "-q"], 0);
    // Somebody else's, from before the turn.
    commit("old", 100, 5);
    let id = app.id.clone();
    app.began(1, &id);
    app.heard(1, "a", What::TurnBegan { by_a_person: true });
    commit("new", 3, 0);
    app.heard(1, "a", What::TurnOver(EndReason::Completed));
    let made = |app: &App| {
        let figures = app.figures();
        (figures.commits_today, figures.additions_7d)
    };
    assert_eq!(made(&app), (1, 3));

    // A session of another workspace sees the same commit.
    app.db
        .insert_workspace(&make_workspace("w2", "r1", "two"))
        .unwrap();
    let other = app.session("w2", "b");
    app.began(2, &other);
    app.turn(2, "b", &[]);
    app.turn(1, "a", &[]);
    assert_eq!(made(&app), (1, 3));

    // The process ends in the middle of a turn.
    app.heard(2, "b", What::TurnBegan { by_a_person: true });
    commit("last", 2, 0);
    app.ended(2);
    assert_eq!(made(&app), (2, 5));
    app.db.delete_workspace_with_summary("w1").unwrap();
    app.turn(1, "a", &[]);
    assert_eq!(made(&app), (2, 5));
}
