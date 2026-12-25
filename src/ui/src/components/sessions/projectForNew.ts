import { useAppStore } from "../../stores/useAppStore";

/** The project that a new session next to this one opens in. Null when it has
 *  to join this row instead: that has a copy of the code of its own, is on
 *  another machine, or has no session left. */
export function projectForNew(workspaceId: string): string | null {
  const { workspaces, sessionsByWorkspace } = useAppStore.getState();
  const ws = workspaces.find((w) => w.id === workspaceId);
  const sessions = sessionsByWorkspace[workspaceId];
  const empty = !!sessions && !sessions.some((s) => s.status === "Active");
  return ws?.in_project && !ws.remote_connection_id && !empty ? ws.repository_id : null;
}
