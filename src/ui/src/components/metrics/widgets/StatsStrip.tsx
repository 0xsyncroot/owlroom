import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { StatTile, Surface } from "../../ui";
import styles from "../metrics.module.css";
import { useAppStore } from "../../../stores/useAppStore";
import type { MetricsRange } from "../../../types/metrics";
import { Sparkline } from "../primitives/Sparkline";
import { formatTokens } from "../../chat/formatTokens";
import { formatChurn, formatCost, formatCount, MINUS } from "../../../utils/format";
import { METRIC_DETAIL_MODAL, METRIC_KEYS, metricDetailModalData, type MetricKey } from "../detail/types";

/** Tile order, with each caption's key. */
const CAPTIONS = {
  sessions: "metric_sessions",
  success: "metric_success",
  commits: "metric_commits",
  churn: "metric_churn",
  cost: "metric_cost",
  tokens: "metric_tokens",
} as const satisfies Record<MetricKey, string>;

const RANGE_KEY = {
  today: "stats_range_today",
  "7d": "stats_range_7d",
  "30d": "stats_range_30d",
} as const satisfies Record<MetricsRange, string>;

/**
 * The six dashboard figures in one strip: sessions, success, commits,
 * churn, cost and tokens. With a range the backend answers the windowed
 * fields for that window (despite names like `sessionsToday`), so the strip
 * names the range once and the captions never do. The daily series keep
 * fixed windows; their tooltips say which.
 */
export function StatsStrip({ range, loading = false }: { range: MetricsRange; loading?: boolean }) {
  const { t } = useTranslation("dashboard");
  const { t: tc } = useTranslation();
  const m = useAppStore((s) => s.dashboardMetrics);
  const openModal = useAppStore((s) => s.openModal);
  const head = <p className={styles.statsHead}>{t(RANGE_KEY[range])}</p>;

  // Until the first answer for a newly picked range lands, the store still
  // holds the previous range's numbers: never show them under the new
  // range. Captions stay so the strip doesn't jump.
  if (loading) {
    return (
      <Surface as="section" className={styles.statsStrip} aria-label={tc("metrics_analytics")} aria-busy="true">
        {head}
        <div className={styles.statsCells}>
          {METRIC_KEYS.map((key) => (
            <StatTile
              key={key}
              compact
              caption={t(CAPTIONS[key])}
              metric={
                <span className={styles.metricPending} role="img" aria-label={tc("loading")}>
                  {"—"}
                </span>
              }
              context={"\u00a0"}
            />
          ))}
        </div>
      </Surface>
    );
  }

  const sessions = m?.sessionsToday ?? 0;
  const active = m?.activeSessions ?? 0;
  const success = m?.successRate30d ?? 0;
  const commits = m?.commitsToday ?? 0;
  const commitSeries = m?.commitsDaily14d ?? [];
  const additions = m?.additions7d ?? 0;
  const deletions = m?.deletions7d ?? 0;
  const cost = m?.cost30dUsd ?? 0;
  const costSeries = m?.costDaily30d ?? [];
  const input = m?.totalInputTokens30d ?? 0;
  const output = m?.totalOutputTokens30d ?? 0;
  const tokenSeries = m?.tokensDaily30d ?? [];
  const cacheRate = m?.cacheHitRate30d ?? 0;
  const successPct = Math.round(Math.max(0, Math.min(1, success)) * 100);
  const removed = deletions > 0 || additions === 0 ? formatChurn(deletions, "removed") : `${MINUS}0`;
  const tokensContext =
    t("tile_tokens_context", { input: formatTokens(input), output: formatTokens(output) }) +
    (input + output > 0 ? t("tile_tokens_cached", { percent: Math.round(cacheRate * 100) }) : "");
  // Each tile opens its detail modal at the dashboard's range.
  const tile = (metric: MetricKey) => ({
    compact: true,
    caption: t(CAPTIONS[metric]),
    tileId: metric,
    onOpen: () => openModal(METRIC_DETAIL_MODAL, metricDetailModalData(metric, range)),
  });

  return (
    <Surface as="section" className={styles.statsStrip} aria-label={tc("metrics_analytics")}>
      {head}
      <div className={styles.statsCells}>
        <StatTile
          {...tile("sessions")}
          metric={formatCount(sessions)}
          context={t("tile_sessions_context", { count: active })}
        />
        <StatTile
          {...tile("success")}
          metric={`${successPct}%`}
          context={t("detail_success_series_rate")}
        >
          <span
            className={styles.ratioTrack}
            role="img"
            aria-label={tc("metrics_ring_aria", { label: `${successPct}%` })}
          >
            <span className={styles.ratioFill} style={{ "--p": `${successPct}%` } as CSSProperties} />
          </span>
        </StatTile>
        <StatTile
          {...tile("commits")}
          metric={formatCount(commits)}
          context={t("detail_context_today", {
            value: formatCount(commitSeries[commitSeries.length - 1] ?? 0),
          })}
        >
          <SeriesChart values={commitSeries} title={tc("metrics_commits_per_day")} />
        </StatTile>
        <StatTile
          {...tile("churn")}
          metric={
            <span className={additions > 0 ? styles.churnAdd : undefined}>
              {formatChurn(additions, "added")}
            </span>
          }
          context={
            <span className={deletions > 0 ? styles.churnDel : undefined}>
              {t("tile_churn_context", { deletions: removed })}
            </span>
          }
        />
        <StatTile
          {...tile("cost")}
          metric={formatCost(cost)}
          context={
            <span title={tc("metrics_usage_est_tooltip")}>
              {t("detail_context_today", {
                value: formatCost(costSeries[costSeries.length - 1] ?? 0),
              })}
            </span>
          }
        >
          <SeriesChart values={costSeries} title={tc("metrics_daily_cost")} />
        </StatTile>
        <StatTile
          {...tile("tokens")}
          metric={formatTokens(input + output)}
          context={<span title={tokensContext}>{tokensContext}</span>}
        >
          <SeriesChart values={tokenSeries} title={tc("metrics_daily_tokens")} />
        </StatTile>
      </div>
    </Surface>
  );
}

/** A cell's sparkline, with its fixed window in the tooltip. */
function SeriesChart({ values, title }: { values: number[]; title: string }) {
  return (
    <span className={styles.seriesChart} title={title}>
      <Sparkline values={values} title={title} width={56} height={20} />
    </span>
  );
}
