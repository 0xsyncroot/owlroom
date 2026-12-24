import { useAppStore, type AppState } from "../../stores/useAppStore";
import { stripTerminalTabs } from "../terminal/terminalStripTabs";

/** The strip is there while something else than the session is open. */
export function selectTabStripNeeded(s: AppState, workspaceId: string | null): boolean {
  if (!workspaceId) return false;
  return (
    (s.diffTabsByWorkspace[workspaceId]?.length ?? 0) > 0 ||
    (s.fileTabsByWorkspace[workspaceId]?.length ?? 0) > 0 ||
    stripTerminalTabs(
      s.terminalTabs[workspaceId] ?? [],
      s.revealedTerminalTabIds[workspaceId] ?? [],
      s.claudetteTerminalEnabled,
    ).length > 0
  );
}

export function useTabStripNeeded(workspaceId: string | null): boolean {
  return useAppStore((s) => selectTabStripNeeded(s, workspaceId));
}
