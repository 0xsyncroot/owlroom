import { memo } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { SignDot } from "../sessions/SessionDot";
import type { SessionSign } from "../sessions/sessionRowState";
import { Surface } from "../ui";
import { cx } from "../ui/cx";
import type { DashboardStatusFilter } from "./dashboardModel";
import type { SessionCounts } from "./sessionRows";
import styles from "./Sessions.module.css";

const COUNTS = [
  { filter: "open", label: "count_open", sign: null },
  { filter: "needs-you", label: "filter_needs_you", sign: "needs-you" },
  { filter: "running", label: "filter_running", sign: "running" },
  { filter: "done", label: "count_done", sign: "done" },
  { filter: "failed", label: "filter_failed", sign: "failed" },
] as const satisfies readonly {
  filter: Exclude<DashboardStatusFilter, "all">;
  label: string;
  sign: SessionSign | null;
}[];

/**
 * How many sessions are open and in what state. Each figure narrows the
 * list below to its sessions; pressing it again shows all.
 */
export const CountRow = memo(function CountRow({ counts }: { counts: SessionCounts }) {
  const { t } = useTranslation("dashboard");
  const filter = useAppStore((s) => s.dashboardStatusFilter);
  const setFilter = useAppStore((s) => s.setDashboardStatusFilter);

  return (
    <Surface level={2} role="group" aria-label={t("status_filter_label")} className={styles.counts}>
      {COUNTS.map(({ filter: own, label, sign }) => {
        const count = counts[own];
        const selected = filter === own;
        return (
          <button
            key={own}
            type="button"
            aria-pressed={selected}
            className={cx(
              styles.count,
              count === 0 && styles.countZero,
              own === "needs-you" && count > 0 && styles.countWaiting,
            )}
            onClick={() => setFilter(selected ? "all" : own)}
          >
            <span className={styles.countNumber}>{count}</span>
            <span className={styles.countLabel}>
              {sign && count > 0 && <SignDot sign={sign} />}
              {t(label)}
            </span>
          </button>
        );
      })}
    </Surface>
  );
}, (a, b) => COUNTS.every(({ filter }) => a.counts[filter] === b.counts[filter]));
