import { memo, useCallback, useContext, useMemo, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { HotkeyActionId } from "../../hotkeys/actions";
import { LevelsAbove } from "../machines/levels";
import { tooltipForBoundHotkey } from "../../hotkeys/display";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { NotSentSign } from "../claude-session/NotSentSign";
import { SessionShareSign } from "../claude-session/SessionShareSign";
import { mayOpenSessions } from "../sessions/mayOpenSessions";
import { closeSessions, createNestedSession, openSession, renameSession } from "../sessions/sessionActions";
import { folderName, groupSessions, sessionNameOrNull } from "../sessions/sessionGroup";
import { useSessionName } from "../sessions/sessionName";
import { topRowSignal, type SessionSignal } from "../sessions/sessionRowState";
import { Icon } from "../ui";
import { JumpShortcutBadge } from "./JumpShortcutBadge";
import { NestedSessions } from "./NestedSessions";
import { openRowMenuAt } from "./openRowMenu";
import { PrTag } from "./PrTag";
import { RowButtons } from "./RowButtons";
import { RowGlyph } from "./RowGlyph";
import { RowNameField } from "./RowNameField";
import { RunningCommands } from "./RunningCommands";
import styles from "./Sidebar.module.css";
import { renameWorkspaceRow, restoreWorkspaceRow } from "./workspaceActions";
import { WorkspaceEnvSpinner } from "./WorkspaceEnvSpinner";
import { WorkspaceScmLinkIcon } from "./WorkspaceScmLinkIcon";

export type WorkspacePointerPhase = "down" | "move" | "up" | "cancel";

/**
 * What a row needs from the sidebar: dragging, which all rows take part in.
 * `Sidebar` hands the same stable object to every row, so `memo` holds.
 */
export interface WorkspaceRowActions {
  onPointer: (
    phase: WorkspacePointerPhase,
    workspaceId: string,
    ev: ReactPointerEvent<HTMLElement>,
  ) => void;
  /** The click that follows a drop is not a click on the row. */
  justDragged: () => boolean;
}

export interface WorkspaceRowProps {
  workspaceId: string;
  selected: boolean;
  /** Repo grouping only: rows can be drag-reordered within their repo. */
  dragEnabled: boolean;
  /** 1..9 in status grouping, for the hold-Cmd jump badge. */
  jumpNumber?: number;
  isDragging: boolean;
  dropPlacement: "before" | "after" | null;
  actions: WorkspaceRowActions;
  /** Set for a factory worker nested under its lead: the row shows the task
   *  title and a role chip in place of the session's title and branch. */
  child?: {
    title: string;
    chip: string;
    chipTitle?: string;
    /** The factory's run for the task is working: show the row as running
     *  even when the workspace's own agent status missed the turn. */
    running?: boolean;
  };
  /** Set for a factory's lead: an ordinary row that shows the factory name
   *  with a collapse chevron and roll-up pills in place of the title and the
   *  turn count. The name can't be changed here. */
  lead?: { name: string; chevron: ReactNode; pills: ReactNode };
}

/**
 * A session in the sidebar with its own copy of the code (a workspace), and
 * under it the other sessions that work on the same files. Reads its state by
 * id, so a change in one workspace re-renders only that row.
 */
export const WorkspaceRow = memo(function WorkspaceRow({
  workspaceId,
  selected,
  dragEnabled,
  jumpNumber,
  isDragging,
  dropPlacement,
  actions,
  child,
  lead,
}: WorkspaceRowProps) {
  const { t } = useTranslation("sidebar");
  const below = useContext(LevelsAbove);
  const ws = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const mayAdd = useAppStore((s) => mayOpenSessions(s, ws?.remote_connection_id));
  const sessions = useAppStore((s) => s.sessionsByWorkspace[workspaceId]);
  const { main, nested } = useMemo(() => groupSessions(sessions), [sessions]);
  const selectedSession = useAppStore((s) => s.selectedSessionIdByWorkspaceId[workspaceId]);
  const foldedInStore = useAppStore((s) => s.sessionFolds[workspaceId] === true);
  const folded = nested.length > 0 && foldedInStore;
  const open = nested.length > 0 && !folded;
  const shown = useMemo(
    () => (main ? (folded ? [main, ...nested.map((n) => n.session)] : [main]) : []),
    [main, nested, folded],
  );
  const others = useMemo(() => (open ? nested.map((n) => n.session) : []), [open, nested]);
  const childRuns = child?.running === true;
  const signal = useCallback(
    (s: AppState): SessionSignal | null => {
      const own = ws ? topRowSignal(s, ws, shown, others) : null;
      return own ?? (childRuns ? { sign: "running" } : null);
    },
    [ws, shown, others, childRuns],
  );

  const envPreparing = useAppStore((s) => {
    const env = s.workspaceEnvironment[workspaceId];
    return env?.status === "preparing" && env.started_at != null;
  });
  const scmSummary = useAppStore((s) => s.scmSummary[workspaceId]);
  // A primitive, so a background SCM poll that changes nothing else in
  // the detail doesn't re-render the row.
  const prNumber = useAppStore((s) => s.scmDetails[workspaceId]?.pull_request?.number);
  const turnCount = useAppStore((s) => {
    if (!s.sidebarShowTurnCount || !main) return 0;
    return s.completedTurns[main.id]?.length ?? 0;
  });
  const showPrTag = useAppStore((s) => s.sidebarShowPrTag);
  const showBranch = useAppStore((s) => s.sidebarShowBranch);
  const keybindings = useAppStore((s) => s.keybindings);
  const sharedId = useAppStore((s) => shown.find((c) => s.claudeSessions[c.id]?.shared)?.id);
  const notSentId = useAppStore((s) => shown.find((c) => s.claudeNotSent[c.id])?.id);
  const nameId = main?.id ?? workspaceId;
  const renaming = useAppStore(
    (s) => s.renamingSession?.place === "sidebar" && s.renamingSession.id === nameId,
  );
  const menuOpen = useAppStore(
    (s) =>
      s.rowMenu?.kind === "session" &&
      s.rowMenu.place === "sidebar" &&
      s.rowMenu.workspaceId === workspaceId &&
      s.rowMenu.sessionId === (main?.id ?? null),
  );

  const name = useSessionName(main, ws, main?.id);
  if (!ws) return null;

  const store = useAppStore.getState();
  const jumpActionId =
    jumpNumber && jumpNumber >= 1 && jumpNumber <= 9
      ? (`global.jump-to-project-${jumpNumber}` as HotkeyActionId)
      : null;
  const jumpLabelText = jumpActionId ? (t("jump_to_workspace", { number: jumpNumber }) ?? "") : "";
  // Only advertise the jump in the tooltip when the shortcut is actually
  // bound — otherwise the row would claim a hotkey the user no longer
  // has, and the badge would be missing to corroborate the lie.
  const jumpTooltip =
    jumpActionId && jumpLabelText
      ? tooltipForBoundHotkey(jumpLabelText, jumpActionId, keybindings, isMacHotkeyPlatform())
      : undefined;

  const title = lead?.name || child?.title || name;
  // Everything the row had no room for, one per line.
  const tooltip = [...new Set([title, name, folderName(ws), ws.branch_name])]
    .filter(Boolean)
    .join("\n");
  const archived = ws.status === "Archived";
  const nestedSelected = selected && open && nested.some((n) => n.session.id === selectedSession);
  const isSelected = selected && !nestedSelected;
  const menu = { kind: "session", workspaceId, sessionId: main?.id ?? null } as const;
  const nestedLabel = t("session_nested_count", { count: nested.length });
  const startRename = () => store.setRenamingSession({ id: nameId, place: "sidebar" });

  // After the name, so that all names start at the same edge.
  const fold =
    lead?.chevron ??
    (nested.length > 0 && (
      <button
        type="button"
        className={styles.chevron}
        data-row-fold=""
        aria-label={t(folded ? "session_unfold" : "session_fold")}
        aria-expanded={open}
        onClick={(e) => {
          e.stopPropagation();
          store.setSessionFold(workspaceId, open);
        }}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        <Icon name={folded ? "chevron-right" : "chevron-down"} size={12} />
      </button>
    ));
  // Nobody works in these: they say so where the dot would be.
  const rest = archived ? (
    <span className={styles.statusIcon} title={t("status_archived_title")}>
      <Icon name="archive" size={14} style={{ color: "var(--text-dim)" }} />
    </span>
  ) : envPreparing ? (
    // An env provider is resolving, and has said so at least once.
    <WorkspaceEnvSpinner workspaceId={ws.id} />
  ) : null;

  return (
    <>
      <div
        role="treeitem"
        aria-level={(child ? 3 : 2) + below}
        aria-selected={isSelected}
        aria-expanded={nested.length > 0 && !lead ? open : undefined}
        tabIndex={-1}
        data-sidebar-row=""
        data-session-row={main?.id ?? ""}
        data-workspace-id={workspaceId}
        data-rename-id={lead ? undefined : nameId}
        data-sidebar-workspace-id={dragEnabled ? ws.id : undefined}
        data-drop-before={(dragEnabled && dropPlacement === "before") || undefined}
        data-drop-after={(dragEnabled && dropPlacement === "after") || undefined}
        data-menu-open={menuOpen || undefined}
        data-tooltip={jumpTooltip}
        data-tooltip-placement="bottom"
        className={`${styles.wsItem} ${isSelected ? styles.wsSelected : ""} ${isDragging ? styles.wsDragging : ""} ${ws.sleeping ? styles.wsSleeping : ""}${child ? ` ${styles.wsChild}` : ""}${lead ? ` ${styles.factoryHeader}` : ""}`}
        onClick={() => {
          if (dragEnabled && actions.justDragged()) return;
          if (main) openSession(workspaceId, main.id);
          else store.selectWorkspace(workspaceId);
        }}
        onAuxClick={(e) => {
          if (e.button === 1 && main && nested.length > 0) void closeSessions(workspaceId, [main]);
        }}
        onContextMenu={(e) => openRowMenuAt(e, menu)}
        onPointerDown={dragEnabled ? (e) => actions.onPointer("down", ws.id, e) : undefined}
        onPointerMove={dragEnabled ? (e) => actions.onPointer("move", ws.id, e) : undefined}
        onPointerUp={dragEnabled ? (e) => actions.onPointer("up", ws.id, e) : undefined}
        onPointerCancel={dragEnabled ? (e) => actions.onPointer("cancel", ws.id, e) : undefined}
      >
        <div className={styles.wsInfo}>
          {renaming && !lead ? (
            <RowNameField
              initialValue={sessionNameOrNull(main, ws, main?.id) ?? ""}
              ariaLabel={t("rename_workspace_aria")}
              onSubmit={(value) => {
                store.setRenamingSession(null);
                void (main ? renameSession(main, value) : renameWorkspaceRow(workspaceId, value));
              }}
              onCancel={() => store.setRenamingSession(null)}
            />
          ) : (
            <span className={styles.wsName} title={tooltip} onDoubleClick={lead ? undefined : startRename}>
              <span className={styles.wsNameText}>{title}</span>
              {fold}
            </span>
          )}
          {showBranch && !lead && !child && !ws.in_project && ws.branch_name && (
            <span className={styles.wsBranch}>{ws.branch_name}</span>
          )}
          {child && (
            <span className={styles.wsRoleChip} title={child.chipTitle}>
              {child.chip}
            </span>
          )}
          <RunningCommands workspaceId={workspaceId} />
        </div>
        {lead?.pills}
        {folded && !lead && (
          <span className={styles.nestedCount} title={nestedLabel} aria-label={nestedLabel}>
            {nested.length}
          </span>
        )}
        {turnCount > 0 && !lead && (
          <span
            className={styles.turnCountBadge}
            title={t("turn_count_title", { count: turnCount })}
            aria-label={t("turn_count_aria", { count: turnCount })}
          >
            <Icon name="chat" size={12} />
            <span className={styles.turnCountNumber}>{turnCount}</span>
          </span>
        )}
        {showPrTag && !archived && <PrTag summary={scmSummary} number={prNumber} />}
        <WorkspaceScmLinkIcon workspaceId={ws.id} />
        {notSentId && <NotSentSign sessionId={notSentId} />}
        {sharedId && <SessionShareSign sessionId={sharedId} />}
        <RowGlyph signal={signal} openId={isSelected ? (selectedSession ?? main?.id ?? null) : null}>
          {rest}
        </RowGlyph>
        <div className={styles.wsActions}>
          {archived && !ws.remote_connection_id && (
            <>
              <button
                type="button"
                className={styles.iconBtn}
                onClick={(e) => {
                  e.stopPropagation();
                  void restoreWorkspaceRow(ws.id);
                }}
                title={t("restore_workspace")}
                aria-label={t("restore_workspace")}
              >
                <Icon name="reset" size={14} />
              </button>
              <button
                type="button"
                className={`${styles.iconBtn} ${styles.iconBtnDanger}`}
                onClick={(e) => {
                  e.stopPropagation();
                  store.openModal("deleteWorkspace", { wsId: ws.id, wsName: ws.name });
                }}
                title={t("delete_workspace")}
                aria-label={t("delete_workspace")}
              >
                <Icon name="delete" size={14} />
              </button>
            </>
          )}
          <RowButtons
            name={title}
            menu={menu}
            addLabel={t("session_new_nested")}
            onAdd={
              archived || ws.sleeping || !mayAdd ? undefined : () => void createNestedSession(workspaceId)
            }
          />
        </div>
        {jumpNumber && <JumpShortcutBadge number={jumpNumber} />}
      </div>
      {open && main && (
        <NestedSessions
          workspaceId={workspaceId}
          main={main}
          nested={nested}
          selectedId={selected ? (selectedSession ?? null) : null}
          label={nestedLabel}
        />
      )}
    </>
  );
});
