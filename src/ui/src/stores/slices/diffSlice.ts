import type { StateCreator } from "zustand";
import { leaveTerminalViewPatch } from "./terminalSlice";
import type {
  DiffFile,
  DiffFileTab,
  DiffViewMode,
} from "../../types";
import type {
  CommitEntry,
  DiffLayer,
  DiffSelection,
  StagedDiffFiles,
} from "../../types/diff";
import type { AppState } from "../useAppStore";

export interface DiffSlice {
  diffFiles: DiffFile[];
  diffMergeBase: string | null;
  diffSelectedFile: string | null;
  diffSelectedLayer: DiffLayer | null;
  /** Counts how often a file's changes were asked for: asking again for the
   *  same one brings it back in sight. */
  diffAsked: number;
  diffStagedFiles: StagedDiffFiles | null;
  diffViewMode: DiffViewMode;
  diffLoading: boolean;
  // Per workspace, the tab with the changes: none or one, at the file and
  // layer that were asked for last.
  diffTabsByWorkspace: Record<string, DiffFileTab[]>;
  // Which diff tab was active per workspace. Saved on workspace switch,
  // restored (with tab-existence validation) when switching back.
  diffSelectionByWorkspace: Record<string, DiffSelection>;
  commitHistory: CommitEntry[] | null;
  diffSelectedCommitHash: string | null;
  setDiffFiles: (
    files: DiffFile[],
    mergeBase: string,
    stagedFiles?: StagedDiffFiles | null,
    commits?: CommitEntry[] | null,
  ) => void;
  setDiffMergeBase: (sha: string) => void;
  setDiffSelectedFile: (path: string | null, layer?: DiffLayer | null) => void;
  setDiffViewMode: (mode: DiffViewMode) => void;
  setDiffLoading: (loading: boolean) => void;
  setCommitHistory: (commits: CommitEntry[] | null) => void;
  setDiffSelectedCommitHash: (hash: string | null) => void;
  clearDiffFiles: () => void;
  clearDiff: () => void;
  // Replace the entire ordered list of diff tabs for a workspace. Used by
  // drag-reorder (volatile — not persisted across restarts; see SessionTabs
  // unified reorder).
  setDiffTabsForWorkspace: (workspaceId: string, tabs: DiffFileTab[]) => void;
  // Show the changes beside the chat, at the given file.
  openDiffTab: (
    workspaceId: string,
    path: string,
    layer?: DiffLayer | null,
  ) => void;
  // Focus an already-open diff tab without mutating the tab list.
  selectDiffTab: (path: string, layer?: DiffLayer | null) => void;
  // Close a diff tab. If it was the active diff, the chat session selected
  // for this workspace becomes active again.
  closeDiffTab: (
    workspaceId: string,
    path: string,
    layer?: DiffLayer | null,
  ) => void;
}

export const createDiffSlice: StateCreator<AppState, [], [], DiffSlice> = (
  set,
) => ({
  diffFiles: [],
  diffMergeBase: null,
  diffSelectedFile: null,
  diffSelectedLayer: null,
  diffAsked: 0,
  diffStagedFiles: null,
  diffViewMode: "Unified",
  diffLoading: false,
  diffTabsByWorkspace: {},
  diffSelectionByWorkspace: {},
  commitHistory: null,
  diffSelectedCommitHash: null,
  setDiffFiles: (files, mergeBase, stagedFiles, commits) =>
    set({
      diffFiles: files,
      diffMergeBase: mergeBase,
      diffStagedFiles: stagedFiles ?? null,
      commitHistory: commits ?? null,
    }),
  setDiffMergeBase: (sha) => set({ diffMergeBase: sha }),
  setDiffSelectedFile: (path, layer) =>
    set({ diffSelectedFile: path, diffSelectedLayer: layer ?? null }),
  setDiffViewMode: (mode) => set({ diffViewMode: mode }),
  setDiffLoading: (loading) => set({ diffLoading: loading }),
  setCommitHistory: (commits) => set({ commitHistory: commits }),
  setDiffSelectedCommitHash: (hash) => set({ diffSelectedCommitHash: hash }),
  clearDiffFiles: () =>
    set({
      diffFiles: [],
      diffMergeBase: null,
      diffStagedFiles: null,
      commitHistory: null,
      diffSelectedCommitHash: null,
    }),
  clearDiff: () =>
    set({
      diffFiles: [],
      diffMergeBase: null,
      diffSelectedFile: null,
      diffSelectedLayer: null,
      diffStagedFiles: null,
      diffTabsByWorkspace: {},
      diffSelectionByWorkspace: {},
      commitHistory: null,
      diffSelectedCommitHash: null,
    }),
  setDiffTabsForWorkspace: (workspaceId, tabs) =>
    set((s) => ({
      diffTabsByWorkspace: {
        ...s.diffTabsByWorkspace,
        [workspaceId]: tabs,
      },
    })),
  openDiffTab: (workspaceId, path, layer) =>
    set((s) => {
      const normalizedLayer = layer ?? null;
      // The pane beside the chat shows an active file before the changes, so
      // opening a diff while a file tab is active would leave the user
      // staring at Monaco. Release the active file pointer for this workspace
      // so the diff actually becomes visible. Only the active pointer is cleared — the file tab itself stays in the strip
      // so the user can switch back. Other workspaces are untouched.
      const wsActiveFile = s.activeFileTabByWorkspace[workspaceId] ?? null;
      const nextActiveFileTabByWorkspace =
        wsActiveFile === null
          ? s.activeFileTabByWorkspace
          : {
              ...s.activeFileTabByWorkspace,
              [workspaceId]: null,
            };
      return {
        diffTabsByWorkspace: {
          ...s.diffTabsByWorkspace,
          [workspaceId]: [{ path, layer: normalizedLayer }],
        },
        diffSelectedFile: path,
        diffSelectedLayer: normalizedLayer,
        diffAsked: s.diffAsked + 1,
        activeFileTabByWorkspace: nextActiveFileTabByWorkspace,
      };
    }),
  selectDiffTab: (path, layer) =>
    set((s) => {
      const normalizedLayer = layer ?? null;
      const isSameSelection =
        s.diffSelectedFile === path && s.diffSelectedLayer === normalizedLayer;
      if (isSameSelection) return leaveTerminalViewPatch(s, s.selectedWorkspaceId);
      return {
        ...leaveTerminalViewPatch(s, s.selectedWorkspaceId),
        diffSelectedFile: path,
        diffSelectedLayer: normalizedLayer,
      };
    }),
  closeDiffTab: (workspaceId, path, layer) =>
    set((s) => {
      const normalizedLayer = layer ?? null;
      const existing = s.diffTabsByWorkspace[workspaceId] ?? [];
      const idx = existing.findIndex(
        (t) => t.path === path && t.layer === normalizedLayer,
      );
      if (idx < 0) return s;
      const nextWsTabs = existing.slice(0, idx).concat(existing.slice(idx + 1));
      const wasActive =
        s.diffSelectedFile === path && s.diffSelectedLayer === normalizedLayer;
      const updates: Partial<AppState> = {
        diffTabsByWorkspace: {
          ...s.diffTabsByWorkspace,
          [workspaceId]: nextWsTabs,
        },
      };
      if (wasActive) {
        // Drop active-diff state: the pane beside the chat closes.
        updates.diffSelectedFile = null;
        updates.diffSelectedLayer = null;
      }
      return updates;
    }),
});
