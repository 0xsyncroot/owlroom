import { useAppStore } from "../../stores/useAppStore";
import { focusChatPrompt } from "../../utils/focusTargets";

/**
 * Show exactly this session and put the cursor in it: its Claude terminal,
 * or the message box of another agent. Works from anywhere in the app.
 */
export function openSessionTerminal(workspaceId: string, sessionId: string): void {
  const store = useAppStore.getState();
  store.selectWorkspace(workspaceId);
  store.clearActiveFileTab(workspaceId);
  store.selectSession(workspaceId, sessionId);
  store.setClaudeHistoryOpen(sessionId, false);
  // A session that wasn't on screen takes the focus as it opens. This is
  // for one that was already there.
  requestAnimationFrame(() => focusChatPrompt());
}
