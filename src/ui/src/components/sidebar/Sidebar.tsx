import { memo, useRef, useState, useMemo, useCallback, useLayoutEffect } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { isAgentBusy } from "../../utils/agentStatus";
import { reorderRepositories, reorderWorkspaces } from "../../services/tauri";
import { Icon, LoadingLabel } from "../ui";
import { SidebarNav } from "./SidebarNav";
import { HelpMenu } from "./HelpMenu";
import { WorkspaceViewMenu } from "./WorkspaceViewMenu";
import { UsageFooterButton } from "./UsageFooterButton";
import { UpdateBanner } from "../layout/UpdateBanner";
import { showPacedNow, usePacedStore } from "../../hooks/usePacedStore";
import { useTabDragReorder } from "../../hooks/useTabDragReorder";
import { TabDragGhost } from "../shared/TabDragGhost";
import { tooltipAttributes, tooltipForBoundHotkey } from "../../hotkeys/display";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import type { HotkeyActionId } from "../../hotkeys/actions";
import {
  baseBranchMap,
  countHiddenSleeping,
  filterSidebarWorkspaces,
  isOnBaseBranch,
  type SidebarWorkspaceFilter,
} from "../../utils/sidebarJumpTargets";
import { HiddenSleepingLine } from "./HiddenSleepingLine";
import {
  computeSidebarView,
  EMPTY_ACTIVITY,
  isRepoFilterActive,
  isWorkspaceDragEnabled,
  parseSidebarActivityKey,
  sidebarActivityKey,
  viewNeedsActivity,
} from "../../utils/sidebarView";
import { SidebarGroupLabel } from "./SidebarGroupLabel";
import { RowMenu } from "../sessions/RowMenu";
import { sessionNameIn } from "../sessions/sessionName";
import { openRowMenuAt } from "./openRowMenu";
import { ProjectHeader } from "./ProjectHeader";
import { ThisMachine } from "../machines/MachineGroup";
import { RemoteSections } from "./RemoteSections";
import { useSidebarKeys } from "./useSidebarKeys";
import { createProjectSession, shareThisMachine } from "./workspaceActions";
import { SidebarNodeRows } from "./SidebarNodeRows";
import { nodeSteadier } from "./steadyNodes";
import type { WorkspaceRowActions } from "./WorkspaceRow";
import {
  buildSidebarNodeGroups,
  nodeGroupJumpWorkspaces,
  sessionsNeedAttention,
  topLevelWorkspaces,
  type SidebarNode,
} from "./sidebarTree";
import styles from "./Sidebar.module.css";
import rowStyles from "./WorkspaceRow.module.css";


export const Sidebar = memo(function Sidebar() {
  const repositories = useAppStore((s) => s.repositories);
  const workspaces = usePacedStore((s) => s.workspaces);
  const selectedWorkspaceId = useAppStore((s) => s.selectedWorkspaceId);
  const selectedRepositoryId = useAppStore((s) => s.selectedRepositoryId);
  const sidebarGroupBy = useAppStore((s) => s.sidebarGroupBy);
  const sidebarSortBy = useAppStore((s) => s.sidebarSortBy);
  const sidebarRepoFilter = useAppStore((s) => s.sidebarRepoFilter);
  const setSidebarRepoFilter = useAppStore((s) => s.setSidebarRepoFilter);
  const sidebarShowArchived = useAppStore((s) => s.sidebarShowArchived);
  const setSidebarShowArchived = useAppStore((s) => s.setSidebarShowArchived);
  const sidebarHideSleeping = useAppStore((s) => s.sidebarHideSleeping);
  const setSidebarHideSleeping = useAppStore((s) => s.setSidebarHideSleeping);
  const sidebarHideBaseBranch = useAppStore((s) => s.sidebarHideBaseBranch);
  const setSidebarHideBaseBranch = useAppStore((s) => s.setSidebarHideBaseBranch);
  const defaultBranches = useAppStore((s) => s.defaultBranches);
  // Agent state and last activity as one primitive, read only when the
  // grouping or sort needs them, so streaming doesn't re-render the list.
  const activityKey = usePacedStore((s) =>
    viewNeedsActivity(s.sidebarGroupBy, s.sidebarSortBy) ? sidebarActivityKey(s) : "",
  );
  const repoCollapsed = useAppStore((s) => s.repoCollapsed);
  const statusGroupCollapsed = useAppStore((s) => s.statusGroupCollapsed);
  const toggleStatusGroupCollapsed = useAppStore((s) => s.toggleStatusGroupCollapsed);
  const openModal = useAppStore((s) => s.openModal);
  const openSettings = useAppStore((s) => s.openSettings);
  const scmSummary = usePacedStore((s) => s.scmSummary);
  const factories = useAppStore((s) => s.factories);
  const tasksByFactory = useAppStore((s) => s.tasksByFactory);
  const factoryExpanded = useAppStore((s) => s.factoryExpanded);
  // Workspaces waiting on the user, as one primitive and only when it can
  // move a factory between PR buckets (`bucketForNode`).
  const attentionKey = usePacedStore((s) =>
    s.sidebarGroupBy === "pr" && s.factories.length > 0
      ? Object.keys(s.sessionsByWorkspace)
          .filter((id) => sessionsNeedAttention(s.sessionsByWorkspace[id]))
          .sort()
          .join("\n")
      : "",
  );
  const setRepositories = useAppStore((s) => s.setRepositories);
  const setWorkspaces = useAppStore((s) => s.setWorkspaces);
  const manualWorkspaceOrderByRepo = useAppStore(
    (s) => s.manualWorkspaceOrderByRepo,
  );
  const markWorkspaceOrderManual = useAppStore(
    (s) => s.markWorkspaceOrderManual,
  );
  const keybindings = useAppStore((s) => s.keybindings);
  const isMac = isMacHotkeyPlatform();
  const { t } = useTranslation("sidebar");

  // Pointer-based reorder state (HTML5 drag-and-drop doesn't work in WKWebView)
  const [draggedRepoId, setDraggedRepoId] = useState<string | null>(null);
  const [dropTargetIdx, setDropTargetIdx] = useState<number | null>(null);
  const repoGroupRefs = useRef<Map<string, HTMLDivElement>>(new Map());
  const dragStartPos = useRef<{ x: number; y: number; id: string; pointerId: number } | null>(null);
  const didDragRef = useRef(false);
  const DRAG_THRESHOLD = 5; // px before drag activates
  // Store-backed optimistic-row state — the orchestrator
  // (`createWorkspaceOrchestrated`) writes `creatingWorkspaceRepoId`
  // for the brief window between the user click and
  // `generateWorkspaceName` returning. As soon as the slug is in
  // hand the orchestrator clears this flag and switches to the
  // optimistic placeholder-workspace pattern (`pendingCreates`); the
  // placeholder workspace itself becomes the spinner row inside the
  // repo group's normal `workspaces` list. So this flag only ever
  // drives the very-brief pre-slug indicator — typically <100ms —
  // and any caller that triggers a create still sees an
  // instantaneous "something is happening" affordance.
  const creatingWorkspaceRepoId = useAppStore((s) => s.creatingWorkspaceRepoId);
  const creatingWorkspace = creatingWorkspaceRepoId
    ? { repoId: creatingWorkspaceRepoId }
    : null;
  const sidebarFilter = useMemo<SidebarWorkspaceFilter>(
    () => ({
      showArchived: sidebarShowArchived,
      hideSleeping: sidebarHideSleeping,
      repoFilter: sidebarRepoFilter,
      hideBaseBranch: sidebarHideBaseBranch,
      baseBranchByRepo: baseBranchMap(repositories, defaultBranches),
    }),
    [repositories, defaultBranches, sidebarShowArchived, sidebarHideSleeping, sidebarRepoFilter, sidebarHideBaseBranch],
  );
  const filteredWorkspaces = useMemo(
    () => filterSidebarWorkspaces(workspaces, sidebarFilter),
    [workspaces, sidebarFilter],
  );
  const showSleeping = useCallback(() => setSidebarHideSleeping(false), [setSidebarHideSleeping]);

  // The groups and rows the sidebar paints, top to bottom, after the view
  // menu's grouping and sort. The Cmd+N handler runs the same function
  // (sidebarViewFromStore), so the visible badge and the jump target can
  // never disagree.
  const sidebarView = useMemo(
    () =>
      computeSidebarView({
        workspaces: filteredWorkspaces,
        repositories,
        repoFilter: sidebarRepoFilter,
        groupBy: sidebarGroupBy,
        sortBy: sidebarSortBy,
        scmSummary,
        manualWorkspaceOrderByRepo,
        activity: activityKey ? parseSidebarActivityKey(activityKey) : EMPTY_ACTIVITY,
        groupCollapsed: statusGroupCollapsed,
      }),
    [
      filteredWorkspaces,
      repositories,
      sidebarRepoFilter,
      sidebarGroupBy,
      sidebarSortBy,
      scmSummary,
      manualWorkspaceOrderByRepo,
      activityKey,
      statusGroupCollapsed,
    ],
  );

  // The view's groups as rows: each factory nested under its lead, and kept
  // whole (in one group) when grouped by PR or agent state.
  const nodeGroups = useMemo(() => {
    const attention = new Set(attentionKey ? attentionKey.split("\n") : []);
    return buildSidebarNodeGroups(sidebarView, sidebarGroupBy, {
      factories,
      tasksByFactory,
      scmSummary,
      needsAttention: (id) => attention.has(id),
    });
  }, [sidebarView, sidebarGroupBy, factories, tasksByFactory, scmSummary, attentionKey]);
  const [steady] = useState(nodeSteadier);
  const shownNodes = useMemo(() => steady(nodeGroups), [steady, nodeGroups]);
  // Rows drag only in manual order: a drop persists the displayed order,
  // which under any other sort would overwrite the saved manual order.
  const workspaceDragEnabled = isWorkspaceDragEnabled(sidebarGroupBy, sidebarSortBy);

  // Workspaces in the order the sidebar renders them; the drag hook
  // hit-tests and reorders against this list. A factory drags as one unit
  // by its lead, so its workers never take part.
  const visuallyOrderedWorkspaces = useMemo(
    () => nodeGroups.flatMap((g) => topLevelWorkspaces(g.nodes)),
    [nodeGroups],
  );

  // Repo drag hit-testing counts every local repo; the project filter may
  // hide some, so drop indicators compare against these indexes.
  const localRepoIndex = useMemo(
    () =>
      new Map(
        repositories.filter((r) => !r.remote_connection_id).map((r, i) => [r.id, i] as const),
      ),
    [repositories],
  );
  const lastDisplayedRepo = sidebarView.displayedRepos[sidebarView.displayedRepos.length - 1];
  const trailingDropIdx = lastDisplayedRepo
    ? (localRepoIndex.get(lastDisplayedRepo.id) ?? -2) + 1
    : null;

  // Index from workspace id → 1-based visible position (1..9 only). A row
  // outside the first 9 gets `undefined` and no badge.
  // Workers inside a collapsed factory are skipped, as `Cmd+N` skips them.
  const jumpNumberById = useMemo(() => {
    const map = new Map<string, number>();
    const rows = nodeGroupJumpWorkspaces(
      nodeGroups,
      sidebarGroupBy,
      statusGroupCollapsed,
      factoryExpanded,
    );
    const cap = Math.min(9, rows.length);
    for (let i = 0; i < cap; i++) {
      map.set(rows[i].id, i + 1);
    }
    return map;
  }, [nodeGroups, sidebarGroupBy, statusGroupCollapsed, factoryExpanded]);
  const jumpNumberFor = useCallback((id: string) => jumpNumberById.get(id), [jumpNumberById]);

  // Drag-reorder for workspaces inside a repo group. Disabled in "by status"
  // grouping mode (option 2A — within-repo only): when the sidebar is grouped
  // by status, sibling workspaces in a status bucket can come from different
  // repos, so the within-repo invariant doesn't apply and we simply skip the
  // pointer handlers there.
  //
  // Items are the full filtered workspace list; isSameGroup enforces that a
  // dragged workspace can only land next to a sibling in the same repo. The
  // hook handles the visual feedback (drop indicator suppressed for invalid
  // targets) and the reorder math; the onReorder callback persists the new
  // per-repo order.
  const workspaceDrag = useTabDragReorder<typeof workspaces[number], string>({
    items: visuallyOrderedWorkspaces,
    dataAttr: "sidebarWorkspaceId",
    // Workspaces stack vertically, so the drop midpoint must be Y-axis.
    // Without this, dragging a workspace toward the bottom of its repo
    // group can never produce an "after" placement on the last sibling
    // (the cursor would have to leave the row to cross an X midpoint).
    orientation: "vertical",
    parseId: (raw) => raw,
    getId: (ws) => ws.id,
    getTitle: (ws) => sessionNameIn(useAppStore.getState(), ws.id, null),
    isSameGroup: (a, b) => a.repository_id === b.repository_id,
    onReorder: (next, draggedId) => {
      // The list may be a moment behind the store.
      const { workspaces } = useAppStore.getState();
      const moved = next.find((w) => w.id === draggedId);
      if (!moved) return;
      // Build the persistence sequence from the visible-order ids of the
      // moved repo, then APPEND any siblings in the same repo that the
      // current filter (e.g. "Show archived" off) hides. Without those
      // hidden tail entries, `reorder_workspaces` would leave them at
      // their stale sort_order — when the user toggles archived workspaces
      // back on, the archived rows could land mid-sequence with
      // duplicated/interleaved values (Copilot review of the second push).
      const visibleRepoIds = next
        .filter((w) => w.repository_id === moved.repository_id)
        .map((w) => w.id);
      const visibleSet = new Set(visibleRepoIds);
      const hiddenTailIds = workspaces
        .filter(
          (w) =>
            w.repository_id === moved.repository_id && !visibleSet.has(w.id),
        )
        // Stable order for hidden siblings: preserve their existing
        // sort_order so a later "show archived" toggle keeps them in the
        // same relative position they were in before the drag.
        .sort((a, b) => a.sort_order - b.sort_order)
        .map((w) => w.id);
      const repoIds = [...visibleRepoIds, ...hiddenTailIds];
      const orderIndex = new Map(repoIds.map((id, i) => [id, i]));
      // Optimistic update: rewrite both the array order AND each
      // workspace's `sort_order` for the moved repo. Reordering the array
      // (not just the field) ensures a second drag in this repo runs the
      // hook against the post-drop sequence, not the stale pre-drag one
      // (Codex P2). Workspaces in other repos pass through untouched.
      const movedRepoIdSet = new Set(repoIds);
      const movedRepoUpdated = repoIds
        .map((id, i) => {
          const ws = workspaces.find((w) => w.id === id);
          return ws ? { ...ws, sort_order: i } : null;
        })
        .filter((w): w is (typeof workspaces)[number] => w !== null);
      const replacements = movedRepoUpdated[Symbol.iterator]();
      const optimistic = workspaces.map((w) => {
        if (movedRepoIdSet.has(w.id)) {
          const r = replacements.next();
          return r.done
            ? { ...w, sort_order: orderIndex.get(w.id) ?? w.sort_order }
            : r.value;
        }
        return w;
      });
      setWorkspaces(optimistic);
      markWorkspaceOrderManual(moved.repository_id);
      showPacedNow();
      void reorderWorkspaces(moved.repository_id, repoIds).catch((err) =>
        console.error("[Sidebar] Failed to persist workspace order:", err),
      );
    },
  });

  // Rows are memoized and get the same `rowActions` object every render,
  // so a store change in one workspace re-renders only that row. The
  // actions read the latest handlers, drag hook and row order through a
  // ref refreshed after each render, so the object itself never changes.
  const rowDepsRef = useRef({ workspaceDrag, visuallyOrderedWorkspaces });
  useLayoutEffect(() => {
    rowDepsRef.current = { workspaceDrag, visuallyOrderedWorkspaces };
  });

  const [rowActions] = useState<WorkspaceRowActions>(() => ({
    justDragged: () => rowDepsRef.current.workspaceDrag.justEnded(),
    onPointer: (phase, wsId, ev) => {
      const deps = rowDepsRef.current;
      const ws = deps.visuallyOrderedWorkspaces.find((w) => w.id === wsId);
      if (!ws) return;
      const handlers = deps.workspaceDrag.getTabHandlers(ws);
      if (phase === "down") handlers.onPointerDown(ev);
      else if (phase === "move") handlers.onPointerMove(ev);
      else if (phase === "up") handlers.onPointerUp(ev);
      else handlers.onPointerCancel(ev);
    },
  }));
  // The header shows the project's page and always opens the group: a click
  // to look at a project must not hide its rows. The chevron is what folds it.
  const openProject = useCallback((repoId: string) => {
    if (didDragRef.current) return;
    const store = useAppStore.getState();
    store.selectRepository(repoId);
    if (store.repoCollapsed[repoId]) store.toggleRepoCollapsed(repoId);
  }, []);
  const keys = useSidebarKeys();

  // Rows that exist also while they are out of sight: the open one, for the
  // keys that go on from it, and one the person is busy with.
  const busyRow = useAppStore((s) => {
    const { renamingSession: renamed, rowMenu: menu } = s;
    if (renamed?.place === "sidebar") {
      const inWorkspace = ([, sessions]: [string, { id: string }[]]) =>
        sessions.some((session) => session.id === renamed.id);
      return Object.entries(s.sessionsByWorkspace).find(inWorkspace)?.[0] ?? renamed.id;
    }
    return menu?.kind === "session" && menu.place === "sidebar" ? menu.workspaceId : null;
  });
  const { draggingId } = workspaceDrag;
  const keep = useMemo(
    () => [selectedWorkspaceId, busyRow, draggingId],
    [selectedWorkspaceId, busyRow, draggingId],
  );
  let rowsAbove = 0;
  const renderNodes = (nodes: readonly SidebarNode[] = [], dragEnabled = false) => {
    const above = rowsAbove;
    rowsAbove += nodes.length;
    return (
      <SidebarNodeRows
        nodes={nodes}
        rowsAbove={above}
        selectedId={selectedWorkspaceId}
        keep={keep}
        dragEnabled={dragEnabled}
        draggingId={dragEnabled ? draggingId : null}
        dropTarget={dragEnabled ? workspaceDrag.dropTarget : null}
        jumpNumberFor={jumpNumberFor}
        actions={rowActions}
      />
    );
  };

  return (
    <div className={styles.sidebar}>
      <div className={styles.header} data-tauri-drag-region>
        <SidebarNav />
        <div className={styles.headingRow} data-tauri-drag-region>
          <h2 className={styles.title} data-tauri-drag-region>
            {t("sidebar_title")}
          </h2>
          <span className={styles.headingButtons}>
            <WorkspaceViewMenu />
            <button
              type="button"
              className={styles.filterToggle}
              onClick={() => openModal("addRepo")}
              title={t("add_repository")}
              aria-label={t("add_repository")}
            >
              <Icon name="add" size={16} />
            </button>
          </span>
        </div>
      </div>

      <div
        className={styles.list}
        role="tree"
        aria-label={t("sidebar_title")}
        onContextMenu={(e) => openRowMenuAt(e, { kind: "list" })}
        {...keys}
      >
        <ThisMachine onContextMenu={(e) => openRowMenuAt(e, { kind: "list" })}>
        {sidebarGroupBy !== "project" && nodeGroups.map(({ group, workspaces: bucketWorkspaces }, groupIdx) => {
          if (group.kind === "none") {
            return (
              <div key={group.key} className={styles.statusGroup}>
                {renderNodes(shownNodes[groupIdx])}
              </div>
            );
          }
          const groupKey = group.key;
          const collapsed = statusGroupCollapsed[groupKey];
          const runningCount = bucketWorkspaces.filter((ws) => isAgentBusy(ws.agent_status)).length;
          return (
            <div key={groupKey} className={styles.statusGroup}>
              <div
                className={styles.statusGroupHeader}
                onClick={() => toggleStatusGroupCollapsed(groupKey)}
              >
                <span className={styles.chevron}><Icon name={collapsed ? "chevron-right" : "chevron-down"} size={14} /></span>
                <span className={styles.repoName}>
                  <SidebarGroupLabel group={group} />
                  {runningCount > 0 && (
                    <span
                      className={styles.runningBadge}
                      title={t("repo_running_count", { count: runningCount })}
                    >
                      {runningCount}
                    </span>
                  )}
                  <span className={styles.statusGroupCount}>{bucketWorkspaces.length}</span>
                </span>
              </div>
              {!collapsed && renderNodes(shownNodes[groupIdx])}
            </div>
          );
        })}
        {sidebarGroupBy !== "project" && filteredWorkspaces.length > 0 && (
          <HiddenSleepingLine
            count={countHiddenSleeping(workspaces, sidebarFilter)}
            onShow={showSleeping}
          />
        )}

        {sidebarGroupBy !== "project" && filteredWorkspaces.length === 0 && (() => {
          const localRepos = repositories.filter((r) => !r.remote_connection_id);
          const hasHiddenArchived =
            !sidebarShowArchived &&
            workspaces.some(
              (ws) =>
                !ws.remote_connection_id &&
                ws.status === "Archived" &&
                (sidebarRepoFilter === "all" || sidebarRepoFilter.includes(ws.repository_id))
            );
          const hasHiddenSleeping =
            sidebarHideSleeping &&
            workspaces.some((ws) => !ws.remote_connection_id && ws.sleeping);
          const baseBranchByRepo = baseBranchMap(repositories, defaultBranches);
          const hasHiddenBaseBranch =
            sidebarHideBaseBranch &&
            workspaces.some((ws) => {
              const base = baseBranchByRepo.get(ws.repository_id);
              return !ws.remote_connection_id && !ws.in_project && !!base && isOnBaseBranch(ws.branch_name, base);
            });
          const repoFilterActive = isRepoFilterActive(sidebarRepoFilter);
          const hasNoWorkspaces = !workspaces.some((ws) => !ws.remote_connection_id);
          const targetRepo = repoFilterActive
            ? localRepos.find((r) => sidebarRepoFilter.includes(r.id) && r.path_valid)
            : localRepos.find((r) => r.path_valid);

          let message: string;
          if (hasHiddenArchived && repoFilterActive) {
            message = t("no_workspaces_archived_for_repo");
          } else if (hasHiddenArchived) {
            message = t("no_workspaces_all_archived");
          } else if (hasNoWorkspaces && localRepos.length === 0) {
            message = t("no_repos");
          } else if (hasNoWorkspaces) {
            message = t("no_workspaces");
          } else if (repoFilterActive) {
            message = t("no_workspaces_repo_filter");
          } else {
            message = t("nothing_to_show");
          }

          return (
            <div className={styles.emptyState}>
              <div className={styles.emptyStateMessage}>{message}</div>
              <div className={styles.emptyStateActions}>
                {hasHiddenArchived && (
                  <button
                    className={styles.emptyStateAction}
                    onClick={() => setSidebarShowArchived(true)}
                  >
                    {t("filter_show_archived")}
                  </button>
                )}
                {hasHiddenSleeping && (
                  <button
                    className={styles.emptyStateAction}
                    onClick={() => setSidebarHideSleeping(false)}
                  >
                    {t("filter_show_sleeping")}
                  </button>
                )}
                {hasHiddenBaseBranch && (
                  <button
                    className={styles.emptyStateAction}
                    onClick={() => setSidebarHideBaseBranch(false)}
                  >
                    {t("filter_show_base_branch")}
                  </button>
                )}
                {repoFilterActive && (
                  <button
                    className={styles.emptyStateAction}
                    onClick={() => setSidebarRepoFilter("all")}
                  >
                    {t("clear_repo_filter")}
                  </button>
                )}
                {hasNoWorkspaces && targetRepo && (
                  <button
                    className={styles.emptyStateAction}
                    onClick={() => void createProjectSession(targetRepo.id)}
                  >
                    {t("new_workspace")}
                  </button>
                )}
              </div>
            </div>
          );
        })()}

        {sidebarGroupBy === "project" && sidebarView.displayedRepos
          .map((repo, repoIdx) => {
          const collapsed = repoCollapsed[repo.id];
          // Repo drag targets index every local repo, including ones the
          // project filter hides; repoIdx counts only the displayed ones.
          const dropIdx = localRepoIndex.get(repo.id) ?? repoIdx;
          const repoJumpNumber = repoIdx < 9 ? repoIdx + 1 : null;
          const repoJumpActionId = repoJumpNumber
            ? (`global.jump-to-project-${repoJumpNumber}` as HotkeyActionId)
            : null;
          const repoJumpLabel = repoJumpNumber
            ? t("jump_to_project", { number: repoJumpNumber }) ?? ""
            : "";
          const jumpTooltip = repoJumpActionId && repoJumpLabel
            ? tooltipForBoundHotkey(
                repoJumpLabel,
                repoJumpActionId,
                keybindings,
                isMac,
              )
            : undefined;

          return (
            <div
              key={repo.id}
              ref={(el) => {
                if (el) repoGroupRefs.current.set(repo.id, el);
                else repoGroupRefs.current.delete(repo.id);
              }}
              className={`${styles.repoGroup} ${draggedRepoId === repo.id ? styles.dragging : ""} ${dropTargetIdx === dropIdx && draggedRepoId && draggedRepoId !== repo.id ? styles.dropTarget : ""}`}
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                // Don't initiate drag from interactive elements (buttons, links).
                const target = e.target as HTMLElement;
                if (target.closest("button, a, input, select")) return;
                const header = target.closest(`.${styles.repoHeader}`);
                if (!header) return;
                // Record start position — don't activate drag until threshold
                dragStartPos.current = { x: e.clientX, y: e.clientY, id: repo.id, pointerId: e.pointerId };
              }}
              onPointerMove={(e) => {
                if (!dragStartPos.current) return;
                if (dragStartPos.current.id !== repo.id) return;

                // Activate drag after threshold
                if (!draggedRepoId) {
                  const dx = e.clientX - dragStartPos.current.x;
                  const dy = e.clientY - dragStartPos.current.y;
                  if (Math.abs(dx) + Math.abs(dy) < DRAG_THRESHOLD) return;
                  e.currentTarget.setPointerCapture(dragStartPos.current.pointerId);
                  setDraggedRepoId(repo.id);
                  didDragRef.current = true;
                  // Prevent text selection while dragging
                  window.getSelection()?.removeAllRanges();
                }
                e.preventDefault();

                // Hit-test: find which repo the pointer is over using midpoint
                const localRepos = repositories.filter((r) => !r.remote_connection_id);
                let targetIdx: number | null = null;
                for (let i = 0; i < localRepos.length; i++) {
                  const el = repoGroupRefs.current.get(localRepos[i].id);
                  if (!el) continue;
                  const rect = el.getBoundingClientRect();
                  const mid = rect.top + rect.height / 2;
                  if (e.clientY < mid) {
                    targetIdx = i;
                    break;
                  }
                  targetIdx = i + 1;
                }
                // Clamp and skip if same position
                if (targetIdx !== null) {
                  const fromIdx = localRepos.findIndex((r) => r.id === repo.id);
                  if (targetIdx === fromIdx || targetIdx === fromIdx + 1) targetIdx = null;
                }
                setDropTargetIdx(targetIdx);
              }}
              onPointerUp={() => {
                const wasActive = draggedRepoId === repo.id;
                if (wasActive && dropTargetIdx !== null) {
                  const localRepos = repositories.filter((r) => !r.remote_connection_id);
                  const fromIdx = localRepos.findIndex((r) => r.id === repo.id);
                  if (fromIdx >= 0) {
                    const reordered = [...localRepos];
                    const [moved] = reordered.splice(fromIdx, 1);
                    const insertIdx = dropTargetIdx > fromIdx ? dropTargetIdx - 1 : dropTargetIdx;
                    reordered.splice(insertIdx, 0, moved);
                    setRepositories([
                      ...reordered,
                      ...repositories.filter((r) => !!r.remote_connection_id),
                    ]);
                    reorderRepositories(reordered.map((r) => r.id)).catch(console.error);
                  }
                }
                dragStartPos.current = null;
                setDraggedRepoId(null);
                setDropTargetIdx(null);
                // Reset didDrag after click fires (click follows pointerup).
                if (didDragRef.current) {
                  requestAnimationFrame(() => { didDragRef.current = false; });
                }
              }}
              onPointerCancel={() => {
                dragStartPos.current = null;
                setDraggedRepoId(null);
                setDropTargetIdx(null);
              }}
              onPointerLeave={() => {
                // Without eager pointer capture, pointerup may not fire if the
                // pointer leaves before the drag threshold. Clear stale state.
                if (!draggedRepoId && dragStartPos.current?.id === repo.id) {
                  dragStartPos.current = null;
                }
              }}
            >
              {draggedRepoId && dropTargetIdx === dropIdx && draggedRepoId !== repo.id && (
                <div className={styles.dropIndicator} />
              )}
              <ProjectHeader
                repo={repo}
                collapsed={!!collapsed}
                selected={selectedRepositoryId === repo.id && !selectedWorkspaceId}
                jumpNumber={repoJumpNumber}
                jumpTooltip={jumpTooltip}
                onOpen={openProject}
              />

              {!collapsed && renderNodes(shownNodes[repoIdx], workspaceDragEnabled)}
              {/* Show loading workspace while creating */}
              {!collapsed && creatingWorkspace && creatingWorkspace.repoId === repo.id && (
                <div className={`${styles.wsItem} ${styles.wsItemLoading}`}>
                  <span className={rowStyles.glyph} aria-hidden="true" />
                  <div className={styles.wsInfo}>
                    <LoadingLabel
                      label={t("creating_workspace")}
                      className={`${styles.wsName} ${styles.wsNamePlaceholder}`}
                    />
                  </div>
                </div>
              )}
              {!collapsed && (
                <HiddenSleepingLine
                  count={countHiddenSleeping(workspaces, sidebarFilter, repo.id)}
                  onShow={showSleeping}
                />
              )}
            </div>
          );
        })}
        {sidebarGroupBy === "project" && draggedRepoId && dropTargetIdx !== null && dropTargetIdx === trailingDropIdx && (
          <div className={styles.dropIndicator} />
        )}

        </ThisMachine>
        <RemoteSections rowsAbove={rowsAbove} />
      </div>

      <UpdateBanner />

      <div className={styles.footer}>
        <div className={styles.footerRow}>
          <button
            className={`${styles.footerBtn} ${styles.footerBtnLabelled}`}
            onClick={() => openModal("addRepo")}
            title={t("add_repository")}
          >
            <Icon name="add" size={16} />
            <span className={styles.footerLabel}>{t("add_repository")}</span>
          </button>
          <button
            className={`${styles.footerBtn} ${styles.footerBtnLabelled}`}
            onClick={() => openSettings()}
            {...tooltipAttributes(t("settings"), "global.open-settings", keybindings, isMac)}
            aria-label={t("settings")}
          >
            <Icon name="settings" size={16} />
            <span className={styles.footerLabel}>{t("settings")}</span>
          </button>
        </div>
        <div className={styles.footerRow}>
          <button
            className={styles.footerBtn}
            onClick={() => openModal("addRemote")}
            title={t("add_remote")}
            aria-label={t("add_remote")}
          >
            <Icon name="web" size={16} />
          </button>
          <ShareButton openModal={openModal} />
          <UsageFooterButton className={styles.footerBtn} />
          <HelpMenu
            buttonClassName={styles.footerBtn}
            triggerLabel={t("help_menu_trigger")}
          />
        </div>
      </div>
      {workspaceDrag.dragGhost && workspaceDrag.draggingId !== null && (
        <TabDragGhost ghost={workspaceDrag.dragGhost} />
      )}
      <RowMenu />
    </div>
  );
});

function ShareButton({ openModal }: { openModal: (name: string) => void }) {
  const { t } = useTranslation("sidebar");
  const running = useAppStore((s) => s.localServerRunning);
  const [loading, setLoading] = useState(false);

  const handleClick = async () => {
    setLoading(true);
    if (await shareThisMachine()) openModal("share");
    setLoading(false);
  };

  return (
    <button
      className={`${styles.footerBtn}${running ? ` ${styles.shareBtnActive}` : ""}`}
      onClick={handleClick}
      title={running ? t("share_active_title") : t("share_inactive_title")}
      aria-label={running ? t("share_active_title") : t("share_inactive_title")}
      disabled={loading}
    >
      <Icon name="share" size={16} />
    </button>
  );
}
