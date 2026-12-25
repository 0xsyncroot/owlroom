import { useCallback, useMemo, useRef, useState, type MouseEvent } from "react";
import { closeStripTerminalTab, terminalFocusGuard } from "../terminal/terminalTabActions";
import { useTranslation } from "react-i18next";
import { Icon } from "../ui";
import { useAppStore } from "../../stores/useAppStore";
import {
  fileBufferKey,
  isFileTabDirty,
} from "../../stores/slices/fileTreeSlice";
import { readWorkspaceFileForViewer } from "../../services/tauri";
import { useTabDragReorder } from "../../hooks/useTabDragReorder";
import { TabDragGhost } from "../shared/TabDragGhost";
import {
  buildWorkspaceTabNavEntries,
  type NavEntry,
  navEntryToUnified,
  sessionNavKey,
  splitUnifiedTabOrder,
} from "./sessionTabsLogic";
import { groupSessions } from "../sessions/sessionGroup";
import { useSessionName } from "../sessions/sessionName";
import { openRowMenuAt } from "../sidebar/openRowMenu";
import { stripTerminalTabs } from "../terminal/terminalStripTabs";
import { TerminalStripTab } from "./TerminalStripTab";
import { AttachmentContextMenu } from "./AttachmentContextMenu";
import { DiscardUnsavedChangesConfirm } from "../files/DiscardUnsavedChangesConfirm";
import { FilePathContextMenu } from "../files/FilePathContextMenu";
import { useFilePathActions } from "../files/useFilePathActions";
import { InlineRenameInput } from "../files/InlineRenameInput";
import { getFileIconName } from "../../utils/fileIcons";
import {
  statusColor,
  statusForOpenFileTab,
  statusLayerForOpenFileTab,
  statusLabel,
} from "../files/fileTreeStatus";
import type {
  ChatSession,
  DiffFileTab,
  DiffLayer,
  FileStatus,
  GitFileLayer,
  TerminalTab,
} from "../../types";
import { TabShell, type NavDirection, type TabDragProps, type TabShellBaseProps } from "./TabShell";
import { useTabContextMenu } from "./useTabContextMenu";
import styles from "./SessionTabs.module.css";

// `NavEntry` and `buildWorkspaceTabNavEntries` are imported from
// `./sessionTabsLogic` so the cycle-tabs hotkey and this component
// agree on the unified order without each rebuilding it from scratch.
// The per-kind key factories (`sessionNavKey` / `diffNavKey` /
// `fileNavKey`) live in the same module and are only consumed there —
// SessionTabs reads `entry.key` off the built nav entries.

interface Props {
  workspaceId: string;
  /** Above the chat: the way back to it, then what is open. The files have
   *  their own strip while they are shown beside it. */
  show?: "all" | "files";
  /** The file whose name is being changed, when others may start that. */
  renaming?: string | null;
  onRenaming?: (path: string | null) => void;
}

// Stable empty array so the selector doesn't return a new `[]` each call when
// this workspace has no sessions loaded yet. `useSyncExternalStore` compares
// consecutive snapshots with `Object.is` and forces a re-render on mismatch;
// a fresh `[]` every call turns that into an infinite render loop.
const EMPTY_SESSIONS: ChatSession[] = [];
const EMPTY_DIFF_TABS: DiffFileTab[] = [];
const EMPTY_FILE_TABS: string[] = [];
const EMPTY_TERMINAL_TABS: TerminalTab[] = [];
const EMPTY_TAB_IDS: number[] = [];

const TAB_KEYS: Partial<Record<string, NavDirection>> = {
  ArrowLeft: "prev",
  ArrowRight: "next",
  Home: "first",
  End: "last",
};

/** The strip above a workspace while files, diffs or terminals are open: the
 *  way back to the session, then those tabs. */
export function SessionTabs({ workspaceId, show = "all", renaming, onRenaming }: Props) {
  const { t } = useTranslation("chat");
  const sessions = useAppStore(
    (s) => s.sessionsByWorkspace[workspaceId] ?? EMPTY_SESSIONS,
  );
  const selectedSessionId = useAppStore(
    (s) => s.selectedSessionIdByWorkspaceId[workspaceId] ?? null,
  );
  const diffTabs = useAppStore(
    (s) => s.diffTabsByWorkspace[workspaceId] ?? EMPTY_DIFF_TABS,
  );
  const diffSelectedFile = useAppStore((s) => s.diffSelectedFile);
  const diffSelectedLayer = useAppStore((s) => s.diffSelectedLayer);
  const diffStagedFiles = useAppStore((s) => s.diffStagedFiles);
  const fileTabs = useAppStore(
    (s) => s.fileTabsByWorkspace[workspaceId] ?? EMPTY_FILE_TABS,
  );
  const activeFileTab = useAppStore(
    (s) => s.activeFileTabByWorkspace[workspaceId] ?? null,
  );
  // Terminal tabs sit in the strip beside chats; the terminal view shows the
  // active one in the main pane.
  const allTerminalTabs = useAppStore(
    (s) => s.terminalTabs[workspaceId] ?? EMPTY_TERMINAL_TABS,
  );
  const revealedTerminalTabIds = useAppStore(
    (s) => s.revealedTerminalTabIds[workspaceId] ?? EMPTY_TAB_IDS,
  );
  const owlroomTerminalEnabled = useAppStore((s) => s.owlroomTerminalEnabled);
  const activeTerminalTabId = useAppStore(
    (s) => s.activeTerminalTabId[workspaceId] ?? null,
  );
  // Same predicate as AppLayout's main-pane choice.
  const terminalViewActive = useAppStore(
    (s) =>
      s.terminalViewByWorkspace[workspaceId] === true &&
      (s.activeTerminalTabId[workspaceId] ?? null) !== null,
  );
  const selectTerminalTab = useAppStore((s) => s.selectTerminalTab);
  const terminalTabs = useMemo(
    () =>
      stripTerminalTabs(allTerminalTabs, revealedTerminalTabIds, owlroomTerminalEnabled),
    [allTerminalTabs, revealedTerminalTabIds, owlroomTerminalEnabled],
  );
  const terminalTabById = useMemo(
    () => new Map(terminalTabs.map((tab) => [tab.id, tab])),
    [terminalTabs],
  );
  const selectSession = useAppStore((s) => s.selectSession);
  const selectDiffTab = useAppStore((s) => s.selectDiffTab);
  const closeDiffTab = useAppStore((s) => s.closeDiffTab);
  const selectFileTab = useAppStore((s) => s.selectFileTab);
  const closeFileTab = useAppStore((s) => s.closeFileTab);
  const clearActiveFileTab = useAppStore((s) => s.clearActiveFileTab);

  // The files stay open beside the chat. A diff needs the room, so they go
  // back to the strip.
  const switchToSession = useCallback(
    (sessionId: string) => selectSession(workspaceId, sessionId),
    [selectSession, workspaceId],
  );
  const switchToDiff = useCallback(
    (path: string, layer: DiffLayer | null) => {
      clearActiveFileTab(workspaceId);
      selectDiffTab(path, layer);
    },
    [clearActiveFileTab, selectDiffTab, workspaceId],
  );

  // Per-instance dirty-close prompt: when the user closes one or more file
  // tabs with unsaved edits, we route through this state instead of
  // dispatching closeFileTab directly. A list (rather than a single path)
  // is required so bulk-close paths ("Close all", "Close others",
  // "Close to the right") can confirm every dirty tab in one prompt
  // instead of overwriting the slot per iteration. Confirming closes the
  // whole batch; cancelling leaves the tabs intact.
  const [pendingClosePaths, setPendingClosePaths] = useState<string[]>([]);
  const [ownRenaming, setOwnRenaming] = useState<string | null>(null);
  const renamingFilePath = renaming === undefined ? ownRenaming : renaming;
  const setRenamingFilePath = onRenaming ?? setOwnRenaming;
  const filePathActions = useFilePathActions(workspaceId);

  // Sessions change in the sidebar. Here is only the open one.
  const session = useMemo(
    () =>
      sessions.find((s) => s.id === selectedSessionId && s.status === "Active") ??
      groupSessions(sessions).main,
    [sessions, selectedSessionId],
  );
  const workspace = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const name = useSessionName(session, workspace, groupSessions(sessions).main?.id);

  // Refs keyed by a unified nav key (sessionNavKey / diffNavKey) so arrow-key
  // navigation can focus any tab in the strip, regardless of kind.
  const tabRefs = useRef<Map<string, HTMLDivElement>>(new Map());

  const tabOrderForWorkspace = useAppStore(
    (s) => s.tabOrderByWorkspace[workspaceId],
  );
  const setTabOrderForWorkspace = useAppStore((s) => s.setTabOrderForWorkspace);
  // Per-kind setters used by `onReorder` to keep the per-kind arrays in
  // sync with the unified order — other call sites (closeFileTab etc.)
  // still consult the per-kind arrays for adjacency, so they have to
  // match the visible order.
  const setFileTabsForWorkspace = useAppStore((s) => s.setFileTabsForWorkspace);
  const setDiffTabsForWorkspace = useAppStore((s) => s.setDiffTabsForWorkspace);

  // The tabs in their order: as dragged, new ones last.
  const allEntries = useMemo<NavEntry[]>(
    () =>
      buildWorkspaceTabNavEntries({
        activeSessions: [],
        diffTabs,
        fileTabs,
        terminalTabs,
        tabOrder: tabOrderForWorkspace,
      }),
    [diffTabs, fileTabs, terminalTabs, tabOrderForWorkspace],
  );
  const filesBeside = show === "all" && activeFileTab !== null;
  const tabEntries = useMemo<NavEntry[]>(() => {
    if (show === "files") return allEntries.filter((e) => e.kind === "file");
    return filesBeside ? allEntries.filter((e) => e.kind !== "file") : allEntries;
  }, [allEntries, filesBeside, show]);
  // Everything the arrow keys go through. The session always stands first.
  const navEntries = useMemo<NavEntry[]>(
    () =>
      session && show === "all"
        ? [{ key: sessionNavKey(session.id), kind: "session", sessionId: session.id }, ...tabEntries]
        : tabEntries,
    [session, show, tabEntries],
  );

  // On drop we split the new order back into its kinds: other code, such as
  // closeFileTab picking its neighbour, reads those lists.
  const navEntryByKey = useMemo(() => {
    const m = new Map<string, NavEntry>();
    for (const e of navEntries) m.set(e.key, e);
    return m;
  }, [navEntries]);

  const tabReorder = useTabDragReorder<NavEntry, string>({
    items: tabEntries,
    dataAttr: "sessionTabKey",
    parseId: (raw) => raw,
    getId: (e) => e.key,
    getTitle: (e) => {
      if (e.kind === "diff" || e.kind === "file") {
        return e.path.split("/").pop() || e.path;
      }
      if (e.kind === "terminal") {
        return terminalTabById.get(e.terminalTabId)?.title ?? "";
      }
      return "";
    },
    onReorder: (next) => {
      const others = allEntries.filter((e) => !tabEntries.includes(e));
      const unified = [...next, ...others].map(navEntryToUnified);
      setTabOrderForWorkspace(workspaceId, unified);
      const split = splitUnifiedTabOrder(unified, [], diffTabs, fileTabs);
      setFileTabsForWorkspace(workspaceId, split.files);
      setDiffTabsForWorkspace(workspaceId, split.diffs);
    },
  });

  // Close handler for file tabs — checks the dirty flag and routes to the
  // confirm-discard modal when there are unsaved edits. Reads dirty from
  // a fresh store snapshot so we always get the latest buffer state, not
  // a stale closure value.
  const requestCloseFileTab = useCallback(
    (path: string) => {
      const dirty = isFileTabDirty(useAppStore.getState(), workspaceId, path);
      if (dirty) {
        setPendingClosePaths([path]);
      } else {
        closeFileTab(workspaceId, path);
      }
    },
    [workspaceId, closeFileTab, setPendingClosePaths],
  );

  // Bulk variant: separate clean from dirty file paths, close clean ones
  // immediately, and queue the dirty ones into a single confirmation
  // prompt. Returns true if the caller can keep going with the rest of the
  // batch (no dirty files), false if the prompt is now blocking and the
  // caller should stop scheduling further closes for this iteration.
  const requestCloseFileTabsBatch = useCallback(
    (paths: string[]): boolean => {
      if (paths.length === 0) return true;
      const state = useAppStore.getState();
      const dirty: string[] = [];
      const clean: string[] = [];
      for (const p of paths) {
        if (isFileTabDirty(state, workspaceId, p)) dirty.push(p);
        else clean.push(p);
      }
      for (const p of clean) closeFileTab(workspaceId, p);
      if (dirty.length > 0) {
        setPendingClosePaths(dirty);
        return false;
      }
      return true;
    },
    [workspaceId, closeFileTab, setPendingClosePaths],
  );

  const closeEntries = useCallback(
    async (entries: NavEntry[]) => {
      const filePaths: string[] = [];
      for (const entry of entries) {
        if (entry.kind === "diff") {
          closeDiffTab(workspaceId, entry.path, entry.layer);
        } else if (entry.kind === "terminal") {
          await closeStripTerminalTab(workspaceId, entry.terminalTabId);
        } else if (entry.kind === "file") {
          filePaths.push(entry.path);
        }
      }
      requestCloseFileTabsBatch(filePaths);
    },
    [closeDiffTab, requestCloseFileTabsBatch, workspaceId],
  );

  // Helper to activate a nav entry (session, terminal, diff, or file tab).
  const selectEntry = useCallback(
    (entry: NavEntry) => {
      if (entry.kind === "session") {
        switchToSession(entry.sessionId);
      } else if (entry.kind === "diff") {
        switchToDiff(entry.path, entry.layer);
      } else if (entry.kind === "terminal") {
        selectTerminalTab(workspaceId, entry.terminalTabId);
      } else {
        selectFileTab(workspaceId, entry.path);
      }
    },
    [switchToSession, switchToDiff, selectFileTab, selectTerminalTab, workspaceId],
  );

  const navigateTabs = useCallback(
    (fromKey: string, direction: NavDirection) => {
      if (navEntries.length === 0) return;
      const idx = navEntries.findIndex((e) => e.key === fromKey);
      if (idx < 0) return;
      let targetIdx: number;
      switch (direction) {
        case "prev":
          targetIdx = (idx - 1 + navEntries.length) % navEntries.length;
          break;
        case "next":
          targetIdx = (idx + 1) % navEntries.length;
          break;
        case "first":
          targetIdx = 0;
          break;
        case "last":
          targetIdx = navEntries.length - 1;
          break;
      }
      const target = navEntries[targetIdx];
      // Keyboard focus stays on the strip, not in the terminal's shell.
      if (target.kind === "terminal") {
        terminalFocusGuard.skipNextFocus = true;
        // Don't let an unconsumed guard (the tab was already showing) eat
        // a later click's focus.
        setTimeout(() => {
          terminalFocusGuard.skipNextFocus = false;
        }, 250);
      }
      selectEntry(target);
      const own = tabRefs.current.get(target.key);
      own?.focus();
      // The strip beside the chat takes the files over.
      requestAnimationFrame(() => {
        if (own?.isConnected) return;
        const file = '[data-testid="file-pane"] [role="tab"][aria-selected="true"]';
        document.querySelector<HTMLElement>(file)?.focus();
      });
    },
    [navEntries, selectEntry],
  );

  const {
    contextMenu,
    contextMenuItems,
    contextMenuEntry,
    openContextMenu,
    closeContextMenu,
  } = useTabContextMenu({
    navEntries: tabEntries,
    navEntryByKey,
    diffStagedFiles,
    closeEntries,
    selectEntry,
  });

  // Convenience helper that builds the drag-reorder slice of props each
  // sub-tab needs. Avoids repeating `tabReorder.getTabHandlers(...)` and the
  // drop-indicator booleans three times in the render block below.
  const dragPropsFor = (navKey: string): TabDragProps | null => {
    const entry = navEntryByKey.get(navKey);
    if (!entry || entry.kind === "session") return null;
    const handlers = tabReorder.getTabHandlers(entry);
    return {
      navKey,
      handlers,
      isDragging: tabReorder.draggingId === navKey,
      dropBefore:
        tabReorder.dropTarget?.id === navKey &&
        tabReorder.dropTarget?.placement === "before",
      dropAfter:
        tabReorder.dropTarget?.id === navKey &&
        tabReorder.dropTarget?.placement === "after",
      isClickSuppressed: tabReorder.justEnded,
    };
  };

  return (
    <div
      className={styles.tabBar}
      role="tablist"
      data-tab-dragging={tabReorder.draggingId !== null || undefined}
    >
      {navEntries.map((entry) => {
        const navKey = entry.key;
        const drag = dragPropsFor(navKey);
        if (entry.kind === "session") {
          if (!session || !workspace) return null;
          return (
            <SessionTab
              key="session"
              navKey={navKey}
              name={name}
              isActive={diffSelectedFile === null && !terminalViewActive}
              onSelect={() => switchToSession(session.id)}
              onNavigate={(direction) => navigateTabs(navKey, direction)}
              onContextMenu={(e) =>
                openRowMenuAt(e, { kind: "session", workspaceId, sessionId: session.id }, "header")
              }
              tabRef={(el) => {
                if (el) tabRefs.current.set(navKey, el);
                else tabRefs.current.delete(navKey);
              }}
            />
          );
        }
        if (entry.kind === "diff") {
          const tab = diffTabs.find(
            (d) => d.path === entry.path && d.layer === entry.layer,
          );
          if (!tab) return null;
          const isActive =
            diffSelectedFile === tab.path &&
            diffSelectedLayer === tab.layer;
          return (
            <DiffTab
              key={navKey}
              tab={tab}
              isActive={isActive}
              onSelect={() => switchToDiff(tab.path, tab.layer)}
              onClose={() => closeDiffTab(workspaceId, tab.path, tab.layer)}
              onNavigate={(direction) => navigateTabs(navKey, direction)}
              onContextMenu={(x, y) => openContextMenu(navKey, x, y)}
              tabRef={(el) => {
                if (el) tabRefs.current.set(navKey, el);
                else tabRefs.current.delete(navKey);
              }}
              drag={drag}
            />
          );
        }
        if (entry.kind === "terminal") {
          const tab = terminalTabById.get(entry.terminalTabId);
          if (!tab) return null;
          return (
            <TerminalStripTab
              key={navKey}
              tab={tab}
              isActive={
                terminalViewActive &&
                activeTerminalTabId === tab.id &&
                diffSelectedFile === null
              }
              onSelect={() => selectTerminalTab(workspaceId, tab.id)}
              onClose={() => void closeEntries([entry])}
              onNavigate={(direction) => navigateTabs(navKey, direction)}
              onContextMenu={(x, y) => openContextMenu(navKey, x, y)}
              tabRef={(el) => {
                if (el) tabRefs.current.set(navKey, el);
                else tabRefs.current.delete(navKey);
              }}
              drag={drag}
            />
          );
        }
        // entry.kind === "file"
        const isActive = activeFileTab === entry.path;
        const gitStatus = statusForOpenFileTab(entry.path, diffStagedFiles);
        const gitLayer = statusLayerForOpenFileTab(entry.path, diffStagedFiles);
        return (
          <FileTab
            key={navKey}
            workspaceId={workspaceId}
            path={entry.path}
            gitStatus={gitStatus}
            gitLayer={gitLayer}
            isActive={isActive}
            onSelect={() => selectFileTab(workspaceId, entry.path)}
            onClose={() => requestCloseFileTab(entry.path)}
            onNavigate={(direction) => navigateTabs(navKey, direction)}
            onContextMenu={(x, y) => openContextMenu(navKey, x, y)}
            renaming={renamingFilePath === entry.path}
            onRenameCommit={async (newName) => {
              try {
                await filePathActions.renamePath(
                  { path: entry.path, isDirectory: false, exists: true },
                  newName,
                );
                setRenamingFilePath(null);
                return true;
              } catch (err) {
                console.error("[SessionTabs] Failed to rename file:", err);
                useAppStore.getState().addToast(
                  t("tab_rename_failed", {
                    error: String(err),
                  }),
                );
                return false;
              }
            }}
            onRenameCancel={() => setRenamingFilePath(null)}
            tabRef={(el) => {
              if (el) tabRefs.current.set(navKey, el);
              else tabRefs.current.delete(navKey);
            }}
            drag={drag}
          />
        );
      })}
      {contextMenu && contextMenuItems && contextMenuEntry?.kind === "file" && (
        <FilePathContextMenu
          workspaceId={workspaceId}
          target={{
            path: contextMenuEntry.path,
            isDirectory: false,
            exists: statusForOpenFileTab(contextMenuEntry.path, diffStagedFiles) !== "Deleted",
          }}
          x={contextMenu.x}
          y={contextMenu.y}
          beforeItems={contextMenuItems}
          onRenameRequest={(target) => setRenamingFilePath(target.path)}
          onClose={closeContextMenu}
        />
      )}
      {contextMenu && contextMenuItems && contextMenuEntry?.kind !== "file" && (
        <AttachmentContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          items={contextMenuItems}
          onClose={closeContextMenu}
        />
      )}
      {pendingClosePaths.length > 0 && (
        <DiscardUnsavedChangesConfirm
          count={pendingClosePaths.length}
          onConfirm={() => {
            for (const p of pendingClosePaths) {
              closeFileTab(workspaceId, p);
            }
            setPendingClosePaths([]);
          }}
          onClose={() => setPendingClosePaths([])}
        />
      )}
      {tabReorder.dragGhost && tabReorder.draggingId !== null && (
        <TabDragGhost ghost={tabReorder.dragGhost} />
      )}
    </div>
  );
}

interface SessionTabProps {
  navKey: string;
  name: string;
  isActive: boolean;
  onSelect: () => void;
  onNavigate: (direction: NavDirection) => void;
  onContextMenu: (e: MouseEvent<HTMLElement>) => void;
  tabRef: (el: HTMLDivElement | null) => void;
}

/** The way back to the session. It doesn't close: that is for its row. */
function SessionTab({
  navKey,
  name,
  isActive,
  onSelect,
  onNavigate,
  onContextMenu,
  tabRef,
}: SessionTabProps) {
  return (
    <div
      ref={tabRef}
      role="tab"
      aria-selected={isActive}
      aria-label={name}
      tabIndex={isActive ? 0 : -1}
      data-session-tab-key={navKey}
      title={name}
      className={`${styles.tab} ${isActive ? styles.active : ""}`}
      onClick={onSelect}
      onContextMenu={onContextMenu}
      onKeyDown={(e) => {
        const direction = TAB_KEYS[e.key];
        if (direction) onNavigate(direction);
        else if (e.key === "Enter" || e.key === " ") onSelect();
        else return;
        e.preventDefault();
      }}
    >
      <span className={styles.icon}>
        <Icon name="chat" size={14} />
      </span>
      <span className={styles.name}>{name}</span>
    </div>
  );
}

interface FileTabProps extends TabShellBaseProps {
  workspaceId: string;
  path: string;
  gitStatus: FileStatus | null;
  gitLayer: GitFileLayer | null;
  renaming: boolean;
  onRenameCommit: (newName: string) => Promise<boolean>;
  onRenameCancel: () => void;
}

function FileTab({
  workspaceId,
  path,
  gitStatus,
  gitLayer,
  renaming,
  onRenameCommit,
  onRenameCancel,
  ...shell
}: FileTabProps) {
  const { t } = useTranslation("chat");
  // Subscribe only to dirty state for this tab's buffer. Reading the whole
  // buffer would re-render the tab on every keystroke; reading just dirty
  // means we re-render only when it crosses the saved/unsaved boundary.
  const dirty = useAppStore(
    (s) =>
      !!s.fileBuffers[fileBufferKey(workspaceId, path)] &&
      s.fileBuffers[fileBufferKey(workspaceId, path)].buffer !==
        s.fileBuffers[fileBufferKey(workspaceId, path)].baseline,
  );
  // Mirror selector for the "external change pending" flag. Set by
  // `applyExternalFileChange` when an on-disk write lands while the
  // buffer was dirty (so the watcher couldn't auto-update without
  // clobbering edits). Clicking the badge opens disk content via
  // `reloadFileBufferFromDisk`, dropping the in-flight edit.
  const externallyChanged = useAppStore(
    (s) =>
      s.fileBuffers[fileBufferKey(workspaceId, path)]?.externallyChanged ===
      true,
  );
  const reloadFileBufferFromDisk = useAppStore(
    (s) => s.reloadFileBufferFromDisk,
  );
  const basename = path.split("/").pop() || path;
  const fileIconName = getFileIconName(basename);
  const statusTitle =
    gitStatus == null
      ? null
      : typeof gitStatus === "string"
        ? gitStatus
        : t("file_tab_renamed_from", { from: gitStatus.Renamed.from });

  return (
    <TabShell
      {...shell}
      closeLabel={t("session_close_file")}
      locked={renaming}
      detachDragWhileLocked
    >
      <span className={styles.icon}>
        <Icon name={fileIconName} size={14} />
      </span>
      {renaming ? (
        <InlineRenameInput
          name={basename}
          className={styles.nameInput}
          ariaLabel={t("tab_rename_aria", { name: basename })}
          onCommit={onRenameCommit}
          onCancel={onRenameCancel}
        />
      ) : (
        <span className={styles.name} title={path}>
          {basename}
          {dirty && (
            <span className={styles.dirtyDot} aria-label={t("file_dirty_aria")} />
          )}
          {externallyChanged && (
            // Click-to-reload affordance — re-reads disk and applies via
            // `reloadFileBufferFromDisk`, which drops the in-flight
            // dirty buffer in exchange for the new disk content. Pointer
            // and keyboard events both stop propagation so the parent
            // tab doesn't steal them: `onClick` covers mouse + native
            // button-activation, `onKeyDown` blocks Enter / Space from
            // bubbling up to the parent's keyboard handler (which
            // calls `preventDefault()` on those keys, which would
            // otherwise suppress the button's own activation).
            <button
              type="button"
              className={styles.externalDot}
              title={t("file_external_change_reload_tooltip")}
              aria-label={t("file_external_change_reload_aria")}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.stopPropagation();
                }
              }}
              onClick={(e) => {
                e.stopPropagation();
                void readWorkspaceFileForViewer(workspaceId, path)
                  .then((res) => {
                    reloadFileBufferFromDisk(
                      workspaceId,
                      path,
                      res.content ?? "",
                      res.size_bytes,
                      res.truncated,
                    );
                  })
                  .catch((err) => {
                    console.error(
                      "[file-tab] reload-from-disk failed",
                      err,
                    );
                  });
              }}
            />
          )}
        </span>
      )}
      {gitStatus && (
        <span
          className={styles.fileStatus}
          style={{ color: statusColor(gitStatus) }}
          title={statusTitle ?? undefined}
          aria-label={statusTitle ?? undefined}
        >
          {statusLabel(gitStatus, gitLayer)}
        </span>
      )}
    </TabShell>
  );
}

interface DiffTabProps extends TabShellBaseProps {
  tab: DiffFileTab;
}

function DiffTab({ tab, ...shell }: DiffTabProps) {
  const { t } = useTranslation("chat");
  // Show just the basename in the tab; the full path goes in the tooltip
  // (mirrors how editors label file tabs). `path.split("/").pop()` is fine
  // because diff paths come from git and use forward slashes on every
  // platform.
  const basename = tab.path.split("/").pop() || tab.path;
  return (
    <TabShell {...shell} closeLabel={t("session_close_diff")}>
      <span className={styles.icon}>
        <Icon name="file-diff" size={14} />
      </span>
      <span className={styles.name} title={tab.path}>
        {basename}
      </span>
    </TabShell>
  );
}
