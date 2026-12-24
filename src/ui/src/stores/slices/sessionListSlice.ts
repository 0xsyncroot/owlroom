import type { StateCreator } from "zustand";
import type { AppState } from "../useAppStore";

/** Where a menu or a name field was opened. Both places show the same one. */
export type SessionPlace = "sidebar" | "header";

/** What the open right-click menu belongs to. */
export type RowMenuTarget =
  | { kind: "session"; workspaceId: string; /** Null on a row that has no session. */ sessionId: string | null }
  | { kind: "project"; repoId: string }
  | { kind: "machine"; connectionId: string }
  | { kind: "list" };

export type OpenRowMenu = RowMenuTarget & { place: SessionPlace; x: number; y: number };

/** The list of sessions at the left: what is folded, which menu is open. */
export interface SessionListSlice {
  /** Rows, by workspace, whose nested sessions are hidden. */
  sessionFolds: Record<string, boolean>;
  /** Machines whose sessions are folded away, by `machineKey`. */
  machineFolds: Record<string, boolean>;
  rowMenu: OpenRowMenu | null;
  renamingSession: { id: string; place: SessionPlace } | null;
  /** The session whose Remote panel is to open as soon as its header shows. */
  remotePanelAsked: string | null;
  /** Sessions whose Claude is on its way from the old run to the next. */
  claudeRestarting: Record<string, boolean>;

  setSessionFold: (workspaceId: string, folded: boolean) => void;
  toggleMachineFold: (key: string) => void;
  openRowMenu: (menu: OpenRowMenu) => void;
  closeRowMenu: () => void;
  setRenamingSession: (renaming: { id: string; place: SessionPlace } | null) => void;
  setClaudeRestarting: (sessionId: string, restarting: boolean) => void;
  askForRemotePanel: (sessionId: string | null) => void;
}

export const createSessionListSlice: StateCreator<AppState, [], [], SessionListSlice> = (set) => ({
  sessionFolds: {},
  machineFolds: {},
  rowMenu: null,
  renamingSession: null,
  claudeRestarting: {},
  remotePanelAsked: null,

  setSessionFold: (workspaceId, folded) =>
    set((s) =>
      (s.sessionFolds[workspaceId] ?? false) === folded
        ? s
        : { sessionFolds: { ...s.sessionFolds, [workspaceId]: folded } },
    ),
  toggleMachineFold: (key) =>
    set((s) => ({ machineFolds: { ...s.machineFolds, [key]: !s.machineFolds[key] } })),
  openRowMenu: (rowMenu) => set({ rowMenu }),
  closeRowMenu: () => set((s) => (s.rowMenu ? { rowMenu: null } : s)),
  setRenamingSession: (renamingSession) => set({ renamingSession }),
  askForRemotePanel: (remotePanelAsked) => set({ remotePanelAsked }),
  setClaudeRestarting: (sessionId, restarting) =>
    set((s) => ({ claudeRestarting: { ...s.claudeRestarting, [sessionId]: restarting } })),
});
