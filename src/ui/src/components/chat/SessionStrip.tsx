import { SessionTabs } from "./SessionTabs";
import { useTabStripNeeded } from "./useTabStripNeeded";

/** The tab strip of the chat pane, while there is something to go back to. */
export function SessionStrip({ workspaceId }: { workspaceId: string }) {
  return useTabStripNeeded(workspaceId) ? <SessionTabs workspaceId={workspaceId} /> : null;
}
