import { memo, useMemo, useState, type CSSProperties, type PointerEvent, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { SignDot } from "../sessions/SessionDot";
import { Button, Icon, Mascot, SegmentedControl, Surface } from "../ui";
import { FIRST_ROWS, useWindowedRows } from "../../hooks/useWindowedRows";
import { usePacedStore } from "../../hooks/usePacedStore";
import { useAppStore } from "../../stores/useAppStore";
import { formatCost } from "../../utils/format";
import { cx } from "../ui/cx";
import type { Model } from "../chat/modelRegistry";
import {
  groupCost,
  GROUP_BY_OPTIONS,
  matchesQuery,
  type DashboardEntry,
  type DashboardGroupBy,
} from "./dashboardModel";
import { rangeProseKey } from "./format";
import { NotRunning } from "./NotRunning";
import { SessionListRow, type SessionListRowProps } from "./SessionListRow";
import { columnsOf, costByRow, gridTemplate } from "./sessionColumns";
import {
  filterRows,
  groupWithWaiting,
  keepPlaces,
  placesOf,
  stateSign,
  WAITING_GROUP,
  type RowPlaces,
  type SessionRow,
  type SessionState,
} from "./sessionRows";
import { stateWord } from "./sessionText";
import { useSessionMenu } from "./useSessionMenu";
import shared from "./DashboardView.module.css";
import styles from "./Sessions.module.css";

const GROUP_KEY = {
  project: "group_project",
  status: "group_status",
  machine: "group_machine",
  none: "group_none",
} as const satisfies Record<DashboardGroupBy, string>;

const SUMMARY_KEY = {
  "needs-you": "live_need_you",
  running: "summary_running",
  done: "summary_done",
  failed: "summary_failed",
} as const satisfies Record<Exclude<SessionState, "idle">, string>;

export interface SessionListProps {
  rows: readonly SessionRow[];
  /** Active workspaces without a row. */
  quiet: readonly DashboardEntry[];
  /** Repo ids in sidebar order, for project groups. */
  repoOrder: readonly string[];
  /** USD per workspace for the range, or null to hide costs. */
  costs: Record<string, number> | null;
  registry: readonly Model[];
  onOpenWorkspace: (workspaceId: string) => void;
  /** Omit to hide the button. */
  onNewWorkspace?: () => void;
}

/** In Sessions.module.css, too. */
const ROW_HEIGHT = 36;
/** What the list keeps when the window is low: a header and five rows. */
const LEAST_LINES = 6;
const rowKey = (row: SessionRow) => row.id;

/** The rows of one group that are on screen. */
const GroupRows = memo(function GroupRows({
  id,
  label,
  rows,
  rowsAbove,
  columns,
  costs,
  costTitle,
  showRepo,
  registry,
  renamingId,
  onMenu,
  onRenamed,
}: {
  id: string;
  label: string;
  rows: readonly SessionRow[];
  rowsAbove: number;
  costs: ReadonlyMap<string, number>;
  renamingId: string | null;
} & Pick<
  SessionListRowProps,
  "columns" | "costTitle" | "showRepo" | "registry" | "onMenu" | "onRenamed"
>) {
  const list = useWindowedRows({
    items: rows,
    keyOf: rowKey,
    estimate: ROW_HEIGHT,
    rowsAbove,
    keep: renamingId,
    spaceAs: "li",
  });
  return (
    <ul
      ref={list.ref as RefObject<HTMLUListElement | null>}
      id={id}
      className={styles.list}
      aria-label={label}
      onFocus={list.onFocus}
    >
      {list.children((row) => (
        <SessionListRow
          key={row.id}
          row={row}
          columns={columns}
          cost={costs.get(row.id)}
          costTitle={costTitle}
          showRepo={showRepo}
          registry={registry}
          renaming={renamingId === row.id}
          onMenu={onMenu}
          onRenamed={onRenamed}
        />
      ))}
    </ul>
  );
});

/** Search, grouping and one row per session; quiet workspaces last. The rows
 *  scroll by themselves: what is above and below stays in the window. */
export const SessionList = memo(function SessionList({
  rows,
  quiet,
  repoOrder,
  costs,
  registry,
  onOpenWorkspace,
  onNewWorkspace,
}: SessionListProps) {
  const { t } = useTranslation("dashboard");
  const query = useAppStore((s) => s.dashboardQuery);
  const setQuery = useAppStore((s) => s.setDashboardQuery);
  const filter = useAppStore((s) => s.dashboardStatusFilter);
  const pickedGroupBy = useAppStore((s) => s.dashboardGroupBy);
  const setGroupBy = useAppStore((s) => s.setDashboardGroupBy);
  const collapsed = useAppStore((s) => s.dashboardCollapsedGroups);
  const toggleCollapsed = useAppStore((s) => s.toggleDashboardGroupCollapsed);
  const clearFilters = useAppStore((s) => s.clearDashboardFilters);
  const remote = useAppStore((s) => s.activeRemoteIds.length > 0);
  const range = useAppStore((s) => s.dashboardRange);
  const { menu, renamingId, openMenu, finishRename } = useSessionMenu();

  // Grouping by machine means nothing once the last one disconnects.
  const groupBy = pickedGroupBy === "machine" && !remote ? "project" : pickedGroupBy;
  const shown = useMemo(() => filterRows(rows, query, filter), [rows, query, filter]);
  const live = useMemo(
    () => groupWithWaiting(shown, groupBy, repoOrder),
    [shown, groupBy, repoOrder],
  );
  // Nothing moves under the pointer. What the person asks for does apply.
  const asked = `${groupBy}\n${filter}\n${query}`;
  const [held, setHeld] = useState<{ asked: string; places: RowPlaces } | null>(null);
  const places = held?.asked === asked ? held.places : null;
  const groups = useMemo(() => (places ? keepPlaces(places, live, rows) : live), [places, live, rows]);
  const hold = (event: PointerEvent) => {
    // A finger is gone before anything could move under it.
    if (event.pointerType !== "touch" && !places) setHeld({ asked, places: placesOf(groups) });
  };

  const above = useMemo(() => {
    let count = 0;
    return new Map(groups.map((g) => [g.key, (count += g.rows.length) - g.rows.length]));
  }, [groups]);
  // Quiet workspaces have no session in any of the counted states.
  const quietShown = useMemo(
    () => (filter === "all" ? quiet.filter((entry) => matchesQuery(entry, query)) : []),
    [quiet, query, filter],
  );
  const filtered = query.trim() !== "" || filter !== "all";
  const costOf = useMemo(() => costByRow(rows, costs), [rows, costs]);
  const showRepo = groupBy !== "project";
  const columns = usePacedStore((s) => columnsOf(rows, s, { repo: showRepo, cost: costOf.size > 0 }));
  const costTitle = t("card_cost_title", { range: t(rangeProseKey(range)) });

  const groupTitle = (key: string, title: string) =>
    key === WAITING_GROUP
      ? t("needs_you_title")
      : groupBy === "status"
      ? stateWord(t, { state: key as SessionState, stopped: false })
      : groupBy === "machine" && key === ""
        ? t("this_machine")
        : title;

  const isOpen = (key: string) => groupBy === "none" || collapsed[`${groupBy}:${key}`] !== true;
  const lines =
    groups.reduce((sum, g) => sum + (groupBy === "none" ? 0 : 1) + (isOpen(g.key) ? g.rows.length : 0), 0) +
    (quietShown.length > 0 ? 1 : 0);
  const listStyle = {
    "--lines": groups.length === 0 ? LEAST_LINES : Math.min(lines, LEAST_LINES),
    "--columns": gridTemplate(columns, false, rows.some((row) => row.connectionId !== null)),
    "--columns-narrow": gridTemplate(columns, true),
  } as CSSProperties;

  return (
    <section className={styles.sessions} aria-labelledby="dashboard-sessions">
      <div className={cx(shared.toolbar, styles.toolbar)}>
        <h2 id="dashboard-sessions" className={shared.sectionTitle}>
          {t("sessions_title")}{" "}
          <span className={shared.sectionCount}>
            {filtered ? t("workspaces_shown", { shown: shown.length, total: rows.length }) : rows.length}
          </span>
        </h2>
        <label className={shared.search}>
          <Icon name="search" size={14} className={shared.searchIcon} />
          <span className={shared.visuallyHidden}>{t("sessions_search_label")}</span>
          <input
            type="search"
            className={shared.searchInput}
            value={query}
            placeholder={t("search_placeholder")}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <div className={shared.groupBy}>
          <span id="dashboard-group-by" className={shared.groupByLabel}>
            {t("group_by")}
          </span>
          <SegmentedControl
            aria-labelledby="dashboard-group-by"
            size="sm"
            value={groupBy}
            onChange={setGroupBy}
            options={GROUP_BY_OPTIONS.filter((g) => g !== "machine" || remote).map((g) => ({
              value: g,
              label: t(GROUP_KEY[g]),
            }))}
          />
        </div>
      </div>

      <Surface
        level={2}
        className={styles.scroller}
        style={listStyle}
        onPointerEnter={hold}
        onPointerMove={hold}
        onPointerLeave={() => setHeld(null)}
      >
      {rows.length === 0 && !filtered && (
        <div className={styles.nothing}>
          <Mascot pose="idle" size={64} />
          <p className={styles.nothingTitle}>{t("nothing_running")}</p>
          {onNewWorkspace && (
            <Button size="sm" onClick={onNewWorkspace}>
              {t("new_workspace")}
            </Button>
          )}
        </div>
      )}
      {filtered && shown.length === 0 && quietShown.length === 0 && (
        <div className={shared.emptyFiltered}>
          <span>{t("sessions_empty_filtered")}</span>
          <Button size="sm" onClick={clearFilters}>
            {t("clear_filters")}
          </Button>
        </div>
      )}

      {groups.map((group) => {
        const collapseKey = `${groupBy}:${group.key}`;
        const listId = `dashboard-group-${collapseKey}`;
        const titled = groupBy !== "none";
        const open = isOpen(group.key);
        const workspaceIds = [...new Set(group.rows.map((row) => row.workspaceId))];
        const total = group.key === WAITING_GROUP ? null : groupCost(workspaceIds.map((id) => ({ id })), costs);
        const title = groupTitle(group.key, group.title);
        return (
          <div key={collapseKey} className={styles.group}>
            {titled && (
              <button
                type="button"
                className={cx(shared.groupHeader, styles.groupHeader)}
                aria-expanded={open}
                aria-controls={listId}
                onClick={() => toggleCollapsed(collapseKey)}
              >
                <Icon
                  name="chevron-down"
                  size={14}
                  className={open ? shared.chevron : `${shared.chevron} ${shared.chevronClosed}`}
                />
                {group.key === WAITING_GROUP && <Mascot pose="needs-you" size={32} />}
                <span className={shared.groupTitle}>{title}</span>
                <span className={shared.groupCount}>{group.rows.length}</span>
                {groupBy !== "status" && (
                  <span className={shared.groupSummary}>
                    {group.summary.map(({ state, count }) => {
                      const sign = stateSign(state);
                      return sign === null || state === "idle" ? null : (
                        <span key={state} className={shared.groupSummaryItem}>
                          <SignDot sign={sign} />
                          {t(SUMMARY_KEY[state], { count })}
                        </span>
                      );
                    })}
                  </span>
                )}
                {total !== null && (
                  <span
                    className={shared.groupCost}
                    title={t("group_cost_title", { range: t(rangeProseKey(range)) })}
                  >
                    {formatCost(total)}
                  </span>
                )}
              </button>
            )}
            {open && (
              <GroupRows
                id={listId}
                label={titled ? title : t("sessions_title")}
                rows={group.rows}
                rowsAbove={Math.min(FIRST_ROWS, above.get(group.key) ?? 0)}
                columns={columns}
                costs={costOf}
                costTitle={costTitle}
                showRepo={showRepo || group.key === WAITING_GROUP}
                registry={registry}
                renamingId={renamingId}
                onMenu={openMenu}
                onRenamed={finishRename}
              />
            )}
          </div>
        );
      })}

      <NotRunning
        entries={quietShown}
        costs={costs}
        registry={registry}
        openByDefault={rows.length === 0 || query.trim() !== ""}
        onOpen={onOpenWorkspace}
      />
      </Surface>
      {menu}
    </section>
  );
});
