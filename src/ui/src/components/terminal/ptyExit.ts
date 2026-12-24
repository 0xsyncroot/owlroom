import { deleteTerminalTab } from "../../services/tauri";
import { findLeafByPtyId } from "../../stores/terminalPaneTree";
import { useAppStore } from "../../stores/useAppStore";

/**
 * A shell ended (the user typed `exit`, or its tab closed). Told by the
 * `pty-exit` event and by the terminal's own output channel, so this may
 * run twice for one shell; the second run finds nothing to do.
 *   1. Drop any running-command entry for this pty (so the sidebar
 *      indicator doesn't go stale). We search workspaceTerminalCommands
 *      directly because the tab/pane may already have been removed
 *      from the store if the user closed it via the X button — in
 *      that path the tab is removed before close_pty fires the EOF.
 *   2. If the pane is still in the tree, close it.
 *   3. If that was the only pane in its tab, close the tab too.
 */
export function handlePtyExit(ptyId: number): void {
  const {
    terminalTabs,
    terminalPaneTrees,
    workspaceTerminalCommands,
    closePane,
    removeTerminalTab,
    clearWorkspaceRunningCommand,
  } = useAppStore.getState();

  // 1. Sweep the workspaceTerminalCommands map for this pty across
  //    every workspace and clear any entry. Cheap (one outer-key
  //    scan) and works even when tabs/panes have already been
  //    cleaned up.
  for (const [wsId, ptyMap] of Object.entries(workspaceTerminalCommands)) {
    if (ptyId in ptyMap) clearWorkspaceRunningCommand(wsId, ptyId);
  }

  // 2. Try to find the owning pane and close it (handles the
  //    `exit`-typed-by-user case where the tab is still mounted).
  for (const [wsId, tabs] of Object.entries(terminalTabs)) {
    for (const tab of tabs) {
      const tree = terminalPaneTrees[tab.id];
      const leaf = tree && findLeafByPtyId(tree, ptyId);
      if (!leaf) continue;
      const remaining = closePane(tab.id, leaf.id);
      if (remaining === null) {
        deleteTerminalTab(tab.id).catch((err) =>
          console.error("Failed to delete terminal tab on exit:", err),
        );
        removeTerminalTab(wsId, tab.id);
      }
      return;
    }
  }
}
