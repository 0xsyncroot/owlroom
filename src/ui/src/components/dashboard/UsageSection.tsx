import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { MetricsRange } from "../../types/metrics";
import { AnalyticsSection, StatsStrip } from "../metrics";
import { Icon, SegmentedControl } from "../ui";
import { UsageLeftCard } from "../usage/UsageLeftCard";
import { rangeLabelKey } from "./format";
import { useRangedMetrics } from "./useDashboardData";
import layout from "../layout/Dashboard.module.css";
import shared from "./DashboardView.module.css";
import styles from "./Sessions.module.css";

const RANGES: readonly MetricsRange[] = ["today", "7d", "30d"];
/** In the folded groups of the window, next to the list's own. */
const FOLD_KEY = "usage";

/** What the work cost and produced: figures for a range and what is left of
 *  the plan. The charts come after them, below what fits the window, like
 *  `children`. Folded, it asks the backend for nothing. */
export function UsageSection({ children }: { children?: ReactNode }) {
  const { t } = useTranslation("dashboard");
  const range = useAppStore((s) => s.dashboardRange);
  const setRange = useAppStore((s) => s.setDashboardRange);
  const folded = useAppStore((s) => s.dashboardCollapsedGroups[FOLD_KEY] === true);
  const toggle = useAppStore((s) => s.toggleDashboardGroupCollapsed);
  const { ready } = useRangedMetrics(folded ? null : range);

  return (
    <>
      <section className={styles.usage} aria-labelledby="dashboard-usage">
        <div className={styles.usageHeader}>
          <h2 className={shared.sectionTitle}>
            <button
              type="button"
              id="dashboard-usage"
              className={styles.usageToggle}
              aria-expanded={!folded}
              aria-controls="dashboard-usage-body"
              onClick={() => toggle(FOLD_KEY)}
            >
              <Icon
                name="chevron-down"
                size={14}
                className={folded ? `${shared.chevron} ${shared.chevronClosed}` : shared.chevron}
              />
              {t("usage_title")}
            </button>
          </h2>
          {!folded && (
            <SegmentedControl
              aria-label={t("range_label")}
              size="sm"
              value={range}
              onChange={setRange}
              options={RANGES.map((r) => ({ value: r, label: t(rangeLabelKey(r)) }))}
            />
          )}
        </div>
        {!folded && (
          <div id="dashboard-usage-body" className={styles.usageBody}>
            <StatsStrip range={range} loading={!ready} />
            <UsageLeftCard />
          </div>
        )}
      </section>
      <div className={styles.after}>
        <div className={styles.afterBody}>
          {children}
          {/* Until the picked range answers, the charts are held as a
              placeholder instead of showing the previous range's data. */}
          {!folded && (
            <div className={ready ? undefined : layout.analyticsPending} aria-busy={ready ? undefined : true}>
              <AnalyticsSection />
            </div>
          )}
        </div>
      </div>
    </>
  );
}
