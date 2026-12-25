import type { AppState } from "../../stores/useAppStore";
import { stripTerminalTabs } from "../terminal/terminalStripTabs";

/** Whether something else than the session is open. */
export function selectTabStripNeeded(s: AppState, workspaceId: string | null): boolean {
  if (!workspaceId) return false;
  return (s.fileTabsByWorkspace[workspaceId]?.length ?? 0) > 0 || hasOtherTabs(s, workspaceId);
}

/** Whether the strip above the chat has something to go to. Files that are
 *  shown beside the chat have their own. */
export function selectStripShown(s: AppState, workspaceId: string): boolean {
  if (s.activeFileTabByWorkspace[workspaceId] != null) return hasOtherTabs(s, workspaceId);
  return selectTabStripNeeded(s, workspaceId);
}

function hasOtherTabs(s: AppState, workspaceId: string): boolean {
  return (
    (s.diffTabsByWorkspace[workspaceId]?.length ?? 0) > 0 ||
    stripTerminalTabs(
      s.terminalTabs[workspaceId] ?? [],
      s.revealedTerminalTabIds[workspaceId] ?? [],
      s.owlroomTerminalEnabled,
    ).length > 0
  );
}
