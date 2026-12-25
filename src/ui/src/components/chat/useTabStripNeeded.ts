import type { AppState } from "../../stores/useAppStore";
import { stripTerminalTabs } from "../terminal/terminalStripTabs";

/** Whether something else than the session is open. */
export function selectTabStripNeeded(s: AppState, workspaceId: string | null): boolean {
  if (!workspaceId) return false;
  return (
    (s.fileTabsByWorkspace[workspaceId]?.length ?? 0) > 0 ||
    (s.diffTabsByWorkspace[workspaceId]?.length ?? 0) > 0 ||
    hasTerminalTabs(s, workspaceId)
  );
}

/** Whether the strip above the chat has something to go to. Files and changes
 *  that are shown beside the chat have their own. */
export function selectStripShown(s: AppState, workspaceId: string): boolean {
  if (selectPaneOpenIn(s, workspaceId)) return hasTerminalTabs(s, workspaceId);
  return selectTabStripNeeded(s, workspaceId);
}

/** Whether a file or the changes of this workspace show beside the chat. */
export function selectPaneOpenIn(s: AppState, workspaceId: string): boolean {
  return (
    s.activeFileTabByWorkspace[workspaceId] != null ||
    (s.selectedWorkspaceId === workspaceId && s.diffSelectedFile !== null)
  );
}

function hasTerminalTabs(s: AppState, workspaceId: string): boolean {
  return (
    stripTerminalTabs(
      s.terminalTabs[workspaceId] ?? [],
      s.revealedTerminalTabIds[workspaceId] ?? [],
      s.owlroomTerminalEnabled,
    ).length > 0
  );
}
