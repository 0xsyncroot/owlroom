use super::super::tests::{
    END_OF_TODAY, RANGES, exec, insert_repo, insert_workspace, setup_db, start_of,
};
use super::super::{MetricDetail, MetricSplit, metric_detail};
use super::*;
use crate::metrics::dashboard_metrics_in_range;
use crate::model::MetricKind;
use std::path::Path;

/// A message of the app's own engine, with what its turn used when `model`
/// is known. Its chat is made when it is new.
fn message(conn: &Connection, id: &str, chat: &str, ws: &str, ts: &str, cost: f64, model: &str) {
    exec(
        conn,
        &format!(
            "INSERT OR IGNORE INTO chat_sessions (id, workspace_id, name) VALUES ('{chat}', '{ws}', '{chat}')"
        ),
    );
    exec(
        conn,
        &format!(
            "INSERT INTO chat_messages (id, workspace_id, chat_session_id, role, content, created_at, cost_usd, input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens)
             VALUES ('{id}', '{ws}', '{chat}', 'assistant', '', {ts}, {cost}, 100, 10, 800, 100)"
        ),
    );
    if !model.is_empty() {
        exec(
            conn,
            &format!(
                "INSERT INTO turn_usage (message_id, chat_session_id, workspace_id, repository_id, backend_kind, model, effort, cost_usd, cost_source, created_at)
                 VALUES ('{id}', '{chat}', '{ws}', 'r', 'codex_native', '{model}', 'high', {cost}, 'reported', {ts})"
            ),
        );
    }
}

/// A message of a native session. `cost` is SQL.
fn native(conn: &Connection, id: &str, chat: &str, turn: &str, ts: &str, cost: &str, model: &str) {
    exec(
        conn,
        &format!(
            "INSERT INTO claude_message_usage (message_id, chat_session_id, workspace_id, repository_id, turn, model, input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens, cost_usd, created_at)
             VALUES ('{id}', '{chat}', 'ws', 'r', '{turn}', '{model}', 1000, 100, 9000, 0, {cost}, {ts})"
        ),
    );
}

fn cost(path: &Path, range: Option<MetricsRange>, split: MetricSplit) -> CostDetail {
    match metric_detail(path, MetricKind::Cost, range, Some(split)).unwrap() {
        MetricDetail::Cost(d) => d,
        other => panic!("{other:?}"),
    }
}

fn tokens(path: &Path, range: Option<MetricsRange>, split: MetricSplit) -> TokensDetail {
    match metric_detail(path, MetricKind::Tokens, range, Some(split)).unwrap() {
        MetricDetail::Tokens(d) => d,
        other => panic!("{other:?}"),
    }
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Whatever the range and the split, the headline is the tile's, and each
/// day's splits add up to it.
#[test]
fn the_headlines_are_those_of_the_tiles() {
    let _tz_lock = crate::metrics::tests::local_tz_lock();
    #[cfg(unix)]
    let _tz = crate::metrics::tests::TzEnvGuard::override_with("America/Los_Angeles");
    for (range, back) in RANGES {
        let (_dir, path) = setup_db();
        let conn = Connection::open(&path).unwrap();
        insert_repo(&conn, "r");
        insert_workspace(&conn, "ws", "r");
        let start = start_of(back);
        let before = format!("datetime({start},'-1 seconds')");
        message(&conn, "m1", "c", "ws", &start, 1.0, "gpt");
        message(&conn, "m2", "c", "ws", &before, 100.0, "");
        message(&conn, "m3", "c", "ws", END_OF_TODAY, 2.0, "");
        native(&conn, "n1", "n", "t", &start, "4.0", "opus");
        native(&conn, "n2", "n", "t", &before, "200.0", "opus");
        native(&conn, "n3", "n", "t", END_OF_TODAY, "NULL", "new");
        exec(
            &conn,
            &format!(
                "INSERT INTO deleted_workspace_summaries (id, workspace_id, workspace_name, repository_id, workspace_created_at, total_cost_usd, total_input_tokens, total_output_tokens, last_message_at)
                 VALUES ('d', 'gone', 'gone', 'r', {start}, 8.0, 7, 3, {start})"
            ),
        );
        let tile = dashboard_metrics_in_range(&path, Some(range)).unwrap();
        for split in [
            MetricSplit::None,
            MetricSplit::Repository,
            MetricSplit::Model,
            MetricSplit::BackendKind,
            MetricSplit::Effort,
        ] {
            let d = cost(&path, Some(range), split);
            assert!(same(d.total_usd, 15.0), "{range:?} {}", d.total_usd);
            assert!(same(d.total_usd, tile.cost_30d_usd));
            assert_eq!(d.daily.len() as i64, back + 1);
            assert!(same(d.daily.iter().map(|p| p.value).sum(), 15.0));
            // Reported: 1 + 2 + 8.
            assert!(same(d.reported_share, 11.0 / 15.0) && same(d.estimated_share, 4.0 / 15.0));
            assert!(same(d.no_model_usd, 10.0));
            assert_eq!(d.repositories.len(), 1);

            let t = tokens(&path, Some(range), split);
            assert_eq!(t.total_tokens, 2 * 110 + 2 * 1100 + 10);
            assert_eq!(
                (t.input_tokens, t.output_tokens),
                (tile.total_input_tokens_30d, tile.total_output_tokens_30d)
            );
            assert_eq!(t.total_tokens, t.input_tokens + t.output_tokens);
            assert_eq!(
                (t.cache_read_tokens, t.cache_creation_tokens),
                (19_600, 200)
            );
            assert_eq!(t.no_model_tokens, 110 + 10);
            if split != MetricSplit::None {
                for p in &d.daily {
                    assert!(same(p.splits.values().sum(), p.value), "{p:?}");
                }
                for p in &t.daily {
                    assert_eq!(p.splits.values().sum::<u64>(), p.value);
                }
            }
        }
    }
}

#[test]
fn a_day_is_split_by_what_each_message_says() {
    let _tz_lock = crate::metrics::tests::local_tz_lock();
    let (_dir, path) = setup_db();
    let conn = Connection::open(&path).unwrap();
    insert_repo(&conn, "r");
    insert_workspace(&conn, "ws", "r");
    let now = "datetime('now')";
    message(&conn, "m1", "c", "ws", now, 1.0, "gpt");
    native(&conn, "n1", "n", "t", now, "4.0", "opus");
    native(&conn, "n2", "n", "t", now, "0.5", "haiku");
    let today = |split| {
        cost(&path, Some(MetricsRange::Today), split).daily[0]
            .splits
            .clone()
    };
    let of = |pairs: &[(&str, f64)]| pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    assert_eq!(
        today(MetricSplit::Model),
        of(&[("gpt", 1.0), ("opus", 4.0), ("haiku", 0.5)])
    );
    assert_eq!(
        today(MetricSplit::BackendKind),
        of(&[("codex_native", 1.0), ("anthropic", 4.5)])
    );
    // Claude's transcripts don't say it.
    assert_eq!(today(MetricSplit::Effort), of(&[("high", 1.0), ("", 4.5)]));
    assert_eq!(today(MetricSplit::Repository), of(&[("r", 5.5)]));
    let d = tokens(&path, Some(MetricsRange::Today), MetricSplit::Model);
    assert_eq!(d.daily[0].splits["opus"], 1100);
}

#[test]
fn the_list_has_each_conversation_once_with_all_it_used() {
    let _tz_lock = crate::metrics::tests::local_tz_lock();
    let (_dir, path) = setup_db();
    let conn = Connection::open(&path).unwrap();
    insert_repo(&conn, "r");
    insert_workspace(&conn, "ws", "r");
    let (now, before) = (END_OF_TODAY, start_of(2));
    exec(
        &conn,
        "INSERT INTO chat_sessions (id, workspace_id, name) VALUES ('n', 'ws', 'Checkout')",
    );
    // Two turns; the first one asked a helper with another model.
    native(&conn, "n1", "n", "t1", &before, "1.0", "opus");
    native(&conn, "n2", "n", "t1", &before, "0.5", "haiku");
    native(&conn, "n3", "n", "t2", now, "2.0", "opus");
    // Its model has no list price.
    native(&conn, "p1", "p", "t", now, "NULL", "new");
    // Its workspace is gone, and nothing says what it was called.
    native(&conn, "g1", "gone", "t", now, "9.0", "opus");
    exec(
        &conn,
        "UPDATE claude_message_usage SET workspace_id = 'gone-ws' WHERE chat_session_id = 'gone'",
    );
    // Claude and another engine in one conversation.
    message(&conn, "m1", "n", "ws", now, 0.25, "gpt");
    message(&conn, "m2", "c", "ws", now, 0.125, "");
    exec(
        &conn,
        "UPDATE chat_sessions SET name = 'New chat' WHERE id = 'c'",
    );

    let week = Some(MetricsRange::SevenDays);
    let list = cost(&path, week, MetricSplit::Model).top_sessions;
    assert_eq!(list.total, 3, "the cost of one is not known");
    let [gone, own, other] = &list.rows[..] else {
        panic!("{list:?}")
    };
    assert_eq!((gone.id.as_str(), &gone.chat_session_id), ("gone", &None));
    assert!(gone.workspace_deleted && gone.workspace_name.is_none());
    assert_eq!(gone.cost_source, CostSource::Estimated);
    assert_eq!(own.chat_session_id.as_deref(), Some("n"));
    assert_eq!(own.workspace_name.as_deref(), Some("ws"));
    assert_eq!(own.session_name.as_deref(), Some("Checkout"));
    assert_eq!(own.repository_name.as_deref(), Some("r-name"));
    assert_eq!(own.models, ["gpt", "haiku", "opus"]);
    assert_eq!((own.turn_count, own.cost_usd), (3, 3.75));
    assert_eq!(own.cost_source, CostSource::Mixed);
    assert_eq!((own.input_tokens, own.cache_read_tokens), (3100, 27_800));
    let days = cost(&path, week, MetricSplit::None).daily;
    assert_eq!(own.days, [&*days[4].date, &*days[6].date]);
    assert_eq!(other.cost_source, CostSource::Reported);
    assert!(other.models.is_empty() && other.session_name.is_none());

    let list = tokens(&path, week, MetricSplit::Model).top_sessions;
    let ids: Vec<_> = list
        .rows
        .iter()
        .map(|row| (&*row.id, row.total_tokens))
        .collect();
    assert_eq!(ids, [("n", 3410), ("gone", 1100), ("p", 1100), ("c", 110)]);
    assert_eq!(list.rows[2].cost_source, CostSource::None);
    // Only what it used in the range.
    let today = cost(&path, Some(MetricsRange::Today), MetricSplit::None).top_sessions;
    assert_eq!(today.rows[1].cost_usd, 2.25);
}

#[test]
fn it_says_since_when_models_are_known_only_if_there_was_something_before() {
    let _tz_lock = crate::metrics::tests::local_tz_lock();
    let (_dir, path) = setup_db();
    let conn = Connection::open(&path).unwrap();
    let since = || cost(&path, None, MetricSplit::Model).first_turn_usage_date;
    let empty = cost(&path, None, MetricSplit::Model);
    assert!(empty.daily.is_empty() && empty.top_sessions.rows.is_empty());
    assert_eq!((empty.total_usd, empty.reported_share), (0.0, 0.0));
    insert_repo(&conn, "r");
    insert_workspace(&conn, "ws", "r");
    native(&conn, "n1", "n", "t", &start_of(1), "1.0", "opus");
    assert_eq!(since(), None);
    message(&conn, "m1", "c", "ws", &start_of(3), 1.0, "");
    let days = cost(&path, None, MetricSplit::Model).daily;
    assert_eq!(days.len(), 4);
    assert_eq!(since(), Some(days[2].date.clone()));
}
