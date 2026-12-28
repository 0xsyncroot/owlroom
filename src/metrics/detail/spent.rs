//! What the work cost and the tokens it took, behind the Cost and Tokens
//! tiles: the same rows and the same window, so the headlines are equal.

use rusqlite::{Connection, Row};

use super::super::native::MODEL_ROWS;
use super::{
    Accum, Buckets, CHAT_NAME, LIST_LIMIT, MetricDetailError, MetricsRange, SeriesSplit, Source,
    WORKSPACE_NAME_JOINS, bucket, read_u64, start_utc_sql,
};
use crate::model::{
    CostDetail, MetricCostSource as CostSource, RowList, TokensDetail, UsageSessionRow,
};

/// Every message with what it used: of the app's own engine, of native
/// sessions, and the frozen sums of deleted workspaces, on the day of their
/// last message. Only a native message always knows its model. Its cost comes
/// from list prices; the others' was reported.
const SPENT_CTE: &str = "
WITH spent AS (
    SELECT 'live' AS source, m.workspace_id,
           COALESCE(m.chat_session_id, m.workspace_id) AS chat_session_id,
           COALESCE(w.repository_id, t.repository_id, '') AS repository_id,
           CASE WHEN t.message_id IS NOT NULL OR m.cost_usd IS NOT NULL THEN m.id END AS turn,
           m.created_at,
           COALESCE(t.model, '') AS model,
           COALESCE(t.backend_kind, '') AS backend_kind,
           COALESCE(t.effort, '') AS effort,
           CASE WHEN m.cost_usd IS NOT NULL
                THEN COALESCE(t.cost_source, 'reported') END AS cost_source,
           COALESCE(m.cost_usd, 0.0) AS cost_usd,
           COALESCE(m.input_tokens, 0) AS input_tokens,
           COALESCE(m.output_tokens, 0) AS output_tokens,
           COALESCE(m.cache_read_tokens, 0) AS cache_read_tokens,
           COALESCE(m.cache_creation_tokens, 0) AS cache_creation_tokens
    FROM chat_messages m
    LEFT JOIN turn_usage t ON t.message_id = m.id
    LEFT JOIN workspaces w ON w.id = m.workspace_id
    UNION ALL
    SELECT 'live', workspace_id, chat_session_id, repository_id,
           COALESCE(turn, message_id), created_at, model, 'anthropic', '',
           CASE WHEN cost_usd IS NOT NULL THEN 'estimated' END,
           COALESCE(cost_usd, 0.0), input_tokens, output_tokens, cache_read_tokens,
           cache_creation_tokens
    FROM claude_message_usage
    UNION ALL
    SELECT 'summary', workspace_id, NULL, repository_id, NULL, last_message_at, '', '', '',
           CASE WHEN total_cost_usd > 0 THEN 'reported' END, total_cost_usd,
           total_input_tokens, total_output_tokens, 0, 0
    FROM deleted_workspace_summaries
    WHERE last_message_at IS NOT NULL
)
";

const DAY: &str = "date(created_at, 'localtime')";
/// What the Tokens tile counts.
const TOKENS: &str = "(input_tokens + output_tokens)";

/// The window of `cost_30d_usd` and `total_input_tokens_30d` on `created_at`
/// (no upper bound).
fn window(range: Option<MetricsRange>) -> String {
    match range {
        Some(r) => format!("created_at >= {}", start_utc_sql(r.days_back())),
        None => "1".to_string(),
    }
}

/// What both details have in common.
struct Spent<T> {
    sums: Buckets<T>,
    /// Of the whole, in `[0, 1]`.
    reported_share: f64,
    estimated_share: f64,
    no_model: f64,
    first_turn_usage_date: Option<String>,
    top_sessions: RowList<UsageSessionRow>,
}

/// `amount` is SQL for what one row of `spent` adds.
fn spent<T: Accum>(
    conn: &Connection,
    range: Option<MetricsRange>,
    split: SeriesSplit,
    amount: &str,
    read: impl Fn(&Row<'_>, usize) -> rusqlite::Result<T>,
) -> Result<Spent<T>, rusqlite::Error> {
    let filter = window(range);
    let src = Source {
        cte: SPENT_CTE,
        table: "spent",
        day: DAY,
        filter: &filter,
        values: &format!("SUM({amount})"),
    };
    let sums = bucket(conn, range, &src, split, read)?;
    let (reported, estimated, no_model): (f64, f64, f64) = conn.query_row(
        &format!(
            "{SPENT_CTE}
             SELECT TOTAL(CASE WHEN cost_source = 'reported' THEN {amount} END),
                    TOTAL(CASE WHEN cost_source = 'estimated' THEN {amount} END),
                    TOTAL(CASE WHEN model = '' THEN {amount} END)
             FROM spent WHERE {filter}"
        ),
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let total = sums.total.weight();
    let share = |part: f64| if total > 0.0 { part / total } else { 0.0 };
    Ok(Spent {
        sums,
        reported_share: share(reported),
        estimated_share: share(estimated),
        no_model,
        first_turn_usage_date: first_turn_usage_date(conn, amount)?,
        top_sessions: top_sessions(conn, &filter, amount)?,
    })
}

/// The first day that knows its models, when something was used before it.
fn first_turn_usage_date(
    conn: &Connection,
    amount: &str,
) -> Result<Option<String>, rusqlite::Error> {
    conn.query_row(
        &format!(
            "{SPENT_CTE}, first(day) AS (
                 SELECT date(MIN(created_at), 'localtime') FROM {MODEL_ROWS}
             )
             SELECT day FROM first
             WHERE EXISTS (SELECT 1 FROM spent WHERE {DAY} < day AND {amount} > 0)
             UNION ALL SELECT NULL
             LIMIT 1"
        ),
        [],
        |row| row.get(0),
    )
}

/// The conversations that took most, at most [`LIST_LIMIT`]. The sums of a
/// deleted workspace belong to none.
fn top_sessions(
    conn: &Connection,
    filter: &str,
    amount: &str,
) -> Result<RowList<UsageSessionRow>, rusqlite::Error> {
    let mut stmt = conn.prepare(&format!(
        "{SPENT_CTE}, picked AS (
             SELECT chat_session_id, MAX(workspace_id) AS workspace_id,
                    MAX(repository_id) AS repository_id,
                    GROUP_CONCAT(DISTINCT NULLIF(model, '')) AS models,
                    GROUP_CONCAT(DISTINCT {DAY}) AS days,
                    COUNT(DISTINCT turn) AS turns,
                    MAX(COALESCE(cost_source, '') = 'reported') AS reported,
                    MAX(COALESCE(cost_source, '') = 'estimated') AS estimated,
                    SUM(cost_usd) AS cost,
                    SUM(input_tokens) AS input, SUM(output_tokens) AS output,
                    SUM(cache_read_tokens) AS cache_read,
                    SUM(cache_creation_tokens) AS cache_creation,
                    SUM({amount}) AS amount
             FROM spent
             WHERE source = 'live' AND {filter}
             GROUP BY chat_session_id
             HAVING SUM({amount}) > 0
         )
         SELECT x.chat_session_id, cs.id, x.workspace_id, COALESCE(w.name, dw.workspace_name),
                w.id IS NULL, x.repository_id, r.name, x.models, x.days, x.turns, x.reported,
                x.estimated, x.cost, x.input, x.output, x.cache_read, x.cache_creation,
                COUNT(*) OVER (), {CHAT_NAME}
         FROM picked x
         LEFT JOIN chat_sessions cs ON cs.id = x.chat_session_id
         {WORKSPACE_NAME_JOINS}
         ORDER BY x.amount DESC, x.chat_session_id
         LIMIT {LIST_LIMIT}"
    ))?;
    let mut total = 0;
    let rows = stmt
        .query_map([], |row| {
            total = read_u64(row, 17)?;
            let (input, output) = (read_u64(row, 13)?, read_u64(row, 14)?);
            Ok(UsageSessionRow {
                id: row.get(0)?,
                chat_session_id: row.get(1)?,
                session_name: row.get(18)?,
                workspace_id: row.get(2)?,
                workspace_name: row.get(3)?,
                workspace_deleted: row.get(4)?,
                repository_id: row.get(5)?,
                repository_name: row.get(6)?,
                models: words(row, 7)?,
                days: words(row, 8)?,
                turn_count: read_u64(row, 9)?,
                cost_source: match (row.get(10)?, row.get(11)?) {
                    (true, true) => CostSource::Mixed,
                    (true, false) => CostSource::Reported,
                    (false, true) => CostSource::Estimated,
                    (false, false) => CostSource::None,
                },
                cost_usd: row.get(12)?,
                total_tokens: input + output,
                input_tokens: input,
                output_tokens: output,
                cache_read_tokens: read_u64(row, 15)?,
                cache_creation_tokens: read_u64(row, 16)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(RowList { rows, total })
}

/// What `GROUP_CONCAT(DISTINCT …)` put together, in order. No model and no
/// day has a comma.
fn words(row: &Row<'_>, i: usize) -> rusqlite::Result<Vec<String>> {
    let all: Option<String> = row.get(i)?;
    let mut words: Vec<String> = all
        .iter()
        .flat_map(|w| w.split(','))
        .map(Into::into)
        .collect();
    words.sort();
    Ok(words)
}

pub(super) fn cost_detail(
    conn: &Connection,
    range: Option<MetricsRange>,
    split: SeriesSplit,
) -> Result<CostDetail, MetricDetailError> {
    let d = spent(conn, range, split, "cost_usd", |row, i| {
        row.get::<_, f64>(i)
    })?;
    Ok(CostDetail {
        total_usd: d.sums.total,
        reported_share: d.reported_share,
        estimated_share: d.estimated_share,
        no_model_usd: d.no_model,
        first_turn_usage_date: d.first_turn_usage_date,
        daily: d.sums.daily,
        repositories: d.sums.repositories,
        top_sessions: d.top_sessions,
    })
}

pub(super) fn tokens_detail(
    conn: &Connection,
    range: Option<MetricsRange>,
    split: SeriesSplit,
) -> Result<TokensDetail, MetricDetailError> {
    let d = spent(conn, range, split, TOKENS, read_u64)?;
    let kinds = conn.query_row(
        &format!(
            "{SPENT_CTE}
             SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0),
                    COALESCE(SUM(cache_read_tokens), 0), COALESCE(SUM(cache_creation_tokens), 0)
             FROM spent WHERE {}",
            window(range)
        ),
        [],
        |row| {
            Ok([
                read_u64(row, 0)?,
                read_u64(row, 1)?,
                read_u64(row, 2)?,
                read_u64(row, 3)?,
            ])
        },
    )?;
    let [
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_creation_tokens,
    ] = kinds;
    Ok(TokensDetail {
        total_tokens: d.sums.total,
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_creation_tokens,
        reported_share: d.reported_share,
        estimated_share: d.estimated_share,
        no_model_tokens: d.no_model as u64,
        first_turn_usage_date: d.first_turn_usage_date,
        daily: d.sums.daily,
        repositories: d.sums.repositories,
        top_sessions: d.top_sessions,
    })
}

#[cfg(test)]
#[path = "spent_tests.rs"]
mod tests;
