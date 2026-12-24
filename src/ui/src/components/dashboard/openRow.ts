import { useAppStore } from "../../stores/useAppStore";
import { openSessionTerminal } from "../claude-session/openSessionTerminal";
import type { SessionRow } from "./sessionRows";

/** Show the row's session with its terminal or message box focused; its
 *  workspace while the session isn't known yet. */
export function openRow(row: Pick<SessionRow, "workspaceId" | "sessionId">): void {
  if (row.sessionId) openSessionTerminal(row.workspaceId, row.sessionId);
  else useAppStore.getState().selectWorkspace(row.workspaceId);
}
