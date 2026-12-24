import { Icon } from "../../ui";
import { useTranslation } from "react-i18next";
import styles from "../metrics.module.css";
import { useAppStore } from "../../../stores/useAppStore";
import { rangeProseKey } from "../../dashboard/format";
import { RepoLeaderboard } from "./RepoLeaderboard";
import { SessionHeatmap } from "./SessionHeatmap";
import { TurnHistogram } from "./TurnHistogram";
import { SlashCommandTop } from "./SlashCommandTop";
import { UsageBreakdown } from "./UsageBreakdown";

/** Next to the folded groups of the dashboard. */
const OPEN_KEY = "analytics:open";

/** The charts: folded until somebody wants them, and then for the window. */
export function AnalyticsSection() {
  const { t } = useTranslation();
  const { t: td } = useTranslation("dashboard");
  const range = useAppStore((s) => s.dashboardRange);
  const open = useAppStore((s) => s.dashboardCollapsedGroups[OPEN_KEY] === true);
  const toggle = useAppStore((s) => s.toggleDashboardGroupCollapsed);

  return (
    <section className={styles.analyticsSection} aria-labelledby="dashboard-analytics">
      <button
        type="button"
        id="dashboard-analytics"
        className={styles.analyticsHeader}
        onClick={() => toggle(OPEN_KEY)}
        aria-expanded={open}
      >
        <Icon name="chevron-down" size={14}
          className={open ? styles.chevron : `${styles.chevron} ${styles.chevronClosed}`}
        />
        <span className={styles.analyticsTitle}>{t("metrics_analytics")}</span>
        <span className={styles.analyticsRange}>{td(rangeProseKey(range))}</span>
      </button>
      {open ? (
        <div className={styles.analyticsGrid}>
          <RepoLeaderboard />
          <SessionHeatmap />
          <TurnHistogram />
          <SlashCommandTop />
          <UsageBreakdown />
        </div>
      ) : null}
    </section>
  );
}
