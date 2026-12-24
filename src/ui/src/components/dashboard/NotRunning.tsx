import type { RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useWindowedRows } from "../../hooks/useWindowedRows";
import { useAppStore } from "../../stores/useAppStore";
import type { Model } from "../chat/modelRegistry";
import { Icon } from "../ui";
import { oldestAgeDays, type DashboardEntry } from "./dashboardModel";
import { rangeProseKey } from "./format";
import { WorkspaceCard } from "./WorkspaceCard";
import shared from "./DashboardView.module.css";
import list from "./Sessions.module.css";

interface NotRunningProps {
  entries: readonly DashboardEntry[];
  costs: Record<string, number> | null;
  registry: readonly Model[];
  /** Folded while sessions are open, so they keep the page; open when these
   *  workspaces are all there is, or what the search is for. */
  openByDefault: boolean;
  onOpen: (workspaceId: string) => void;
}

/** Workspaces with no session to report on, as cards in one group. */
export function NotRunning({ entries, costs, registry, openByDefault, onOpen }: NotRunningProps) {
  const { t } = useTranslation("dashboard");
  // One key per default, so that a press always flips what is on screen.
  const key = openByDefault ? "not-running:open" : "not-running:folded";
  const toggled = useAppStore((s) => s.dashboardCollapsedGroups[key] === true);
  const toggle = useAppStore((s) => s.toggleDashboardGroupCollapsed);
  if (entries.length === 0) return null;

  const open = toggled !== openByDefault;
  const oldest = oldestAgeDays(entries, Date.now());
  return (
    <div className={`${shared.group} ${list.group}`}>
      <button
        type="button"
        className={`${shared.groupHeader} ${list.groupHeader}`}
        aria-expanded={open}
        aria-controls="dashboard-not-running"
        onClick={() => toggle(key)}
      >
        <Icon
          name="chevron-down"
          size={14}
          className={open ? shared.chevron : `${shared.chevron} ${shared.chevronClosed}`}
        />
        <span className={shared.groupTitle}>{t("not_running")}</span>
        <span className={shared.groupCount}>{entries.length}</span>
        {oldest !== null && oldest > 0 && (
          <span className={shared.groupSummary}>
            <span className={shared.groupSummaryItem}>{t("not_running_oldest", { count: oldest })}</span>
          </span>
        )}
      </button>
      {open && <Cards entries={entries} costs={costs} registry={registry} onOpen={onOpen} />}
    </div>
  );
}

const CARD_HEIGHT = 170;
const entryKey = (entry: DashboardEntry) => entry.id;

function Cards({ entries, costs, registry, onOpen }: Omit<NotRunningProps, "openByDefault">) {
  const { t } = useTranslation("dashboard");
  const range = useAppStore((s) => s.dashboardRange);
  const grid = useWindowedRows({
    items: entries,
    keyOf: entryKey,
    estimate: CARD_HEIGHT,
    spaceAs: "div",
  });
  return (
    <div
      ref={grid.ref as RefObject<HTMLDivElement | null>}
      id="dashboard-not-running"
      className={`${shared.grid} ${list.quietCards}`}
      onFocus={grid.onFocus}
    >
      {grid.children((entry) => (
        <WorkspaceCard
          key={entry.id}
          workspaceId={entry.id}
          status={entry.status}
          showRepo
          cost={costs ? costs[entry.id] : undefined}
          costTitle={t("card_cost_title", { range: t(rangeProseKey(range)) })}
          registry={registry}
          onOpen={onOpen}
        />
      ))}
    </div>
  );
}
