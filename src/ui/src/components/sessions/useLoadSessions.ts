import { useEffect } from "react";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { loadSessions } from "./sessionActions";

/** Not one that is only shown while the real one is being made. */
function isMade(s: AppState, workspaceId: string): boolean {
  return !(workspaceId in s.pendingCreates) && !(workspaceId in s.pendingForks);
}

/**
 * Rows are called what their sessions are called, so fetch the sessions of
 * every workspace that is shown, one after the other, and again those of the
 * one that is opened.
 */
export function useLoadSessions(): void {
  const selected = useAppStore((s) =>
    s.selectedWorkspaceId && isMade(s, s.selectedWorkspaceId) ? s.selectedWorkspaceId : null,
  );
  const archivedShown = useAppStore((s) => s.sidebarShowArchived);

  useEffect(() => {
    if (selected) void loadSessions(selected);
  }, [selected]);

  useEffect(() => {
    let stopped = false;
    let busy = false;
    const asked = new Set<string>();
    const next = (s: AppState) =>
      s.workspaces.find(
        (ws) =>
          !asked.has(ws.id) &&
          !s.sessionsLoadedByWorkspace[ws.id] &&
          (ws.status === "Active" || archivedShown) &&
          isMade(s, ws.id),
      );
    const run = async () => {
      if (busy) return;
      busy = true;
      for (let ws = next(useAppStore.getState()); ws && !stopped; ws = next(useAppStore.getState())) {
        asked.add(ws.id);
        await loadSessions(ws.id);
      }
      busy = false;
    };
    void run();
    const unsubscribe = useAppStore.subscribe((s, prev) => {
      if (s.workspaces !== prev.workspaces) void run();
    });
    return () => {
      stopped = true;
      unsubscribe();
    };
  }, [archivedShown]);
}
