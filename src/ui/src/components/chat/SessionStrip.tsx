import { SessionTabs } from "./SessionTabs";
import { useAppStore } from "../../stores/useAppStore";
import { selectStripShown } from "./useTabStripNeeded";

/** The tab strip of the chat pane, while there is something to go back to. */
export function SessionStrip({ workspaceId }: { workspaceId: string }) {
  const shown = useAppStore((s) => selectStripShown(s, workspaceId));
  return shown ? <SessionTabs workspaceId={workspaceId} /> : null;
}
