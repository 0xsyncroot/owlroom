import { useAppStore } from "../../stores/useAppStore";
import { selectTabStripNeeded } from "../chat/useTabStripNeeded";
import { rowBeside } from "../sidebar/rowBeside";
import { openSession } from "./sessionActions";

const ROW = "[data-session-row]";

/**
 * "Next tab" and "previous tab". While files, diffs or terminals are open it
 * goes through those tabs and the sessions on the same files. Else through
 * the sessions as the sidebar lists them, so a folded one is passed over.
 */
export function stepThroughSessions(direction: "prev" | "next", doc: Document = document): void {
  const store = useAppStore.getState();
  if (selectTabStripNeeded(store, store.selectedWorkspaceId)) {
    store.cycleWorkspaceTab(direction);
    return;
  }
  const list = doc.querySelector(ROW)?.closest('[role="tree"]') ?? doc;
  const open = list.querySelector(`${ROW}[aria-selected="true"]`);
  const step = direction === "next" ? 1 : -1;
  // None is open, or its row is folded away: begin at the near end.
  const target = (open && rowBeside(list, open, step, ROW)) ?? rowBeside(list, null, step, ROW);
  if (!target || target === open) return;
  const { sessionRow, workspaceId } = target.dataset;
  if (sessionRow && workspaceId) openSession(workspaceId, sessionRow);
  else if (workspaceId) store.selectWorkspace(workspaceId);
  target.scrollIntoView?.({ block: "nearest" });
}
