import type { AppState } from "../../stores/useAppStore";
import {
  sessionSignal,
  strongestSignal,
  topRowSignal,
  type SessionSignal,
} from "../sessions/sessionRowState";

type Known = Parameters<typeof topRowSignal>[0] &
  Pick<AppState, "workspaces" | "sessionsByWorkspace" | "selectedWorkspaceId">;

/** The active workspaces of a machine; null is this one. */
const workspacesOf = (s: Known, connectionId: string | null) =>
  s.workspaces.filter(
    (ws) => (ws.remote_connection_id ?? null) === connectionId && ws.status === "Active",
  );

const openSessions = (s: Known, workspaceId: string) =>
  (s.sessionsByWorkspace[workspaceId] ?? []).filter((session) => session.status === "Active");

/** The workspaces of another machine that have to do with this person: a
 *  session in it is shared, or something is going on there. Null when nothing
 *  tells them apart, as with an older machine. */
export function sharedWithMe(s: Known, connectionId: string): Set<string> | null {
  const mine = new Set<string>();
  for (const session of Object.values(s.claudeSessions)) {
    if (session.connectionId === connectionId) mine.add(session.workspace_id);
  }
  if (mine.size === 0) return null;
  for (const ws of workspacesOf(s, connectionId)) {
    if (mine.has(ws.id)) continue;
    if (ws.id === s.selectedWorkspaceId || topRowSignal(s, ws, openSessions(s, ws.id))) mine.add(ws.id);
  }
  return mine;
}

export interface MachineSummary {
  sessions: number;
  needYou: number;
  /** Purple while they only wait for an answer to a tag, else yellow. */
  needSign: "needs-you" | "tagged";
  signal: SessionSignal | null;
}

/** For the state asked about last: a header asks three times. */
const known = new WeakMap<Known, Map<string | null, MachineSummary>>();

/** What goes on on a machine, for its header. On another one only what this
 *  person can open counts. */
export function machineSummary(s: Known, connectionId: string | null): MachineSummary {
  const all = known.get(s) ?? new Map<string | null, MachineSummary>();
  known.set(s, all);
  const summary = all.get(connectionId) ?? summaryOf(s, connectionId);
  all.set(connectionId, summary);
  return summary;
}

function summaryOf(s: Known, connectionId: string | null): MachineSummary {
  const mine = connectionId === null ? null : sharedWithMe(s, connectionId);
  let sessions = 0;
  let needYou = 0;
  let decisions = 0;
  const signals: (SessionSignal | null)[] = [];
  for (const ws of workspacesOf(s, connectionId)) {
    if (mine && !mine.has(ws.id)) continue;
    const open = openSessions(s, ws.id);
    const shown = mine ? open.filter((session) => s.claudeSessions[session.id]) : open;
    sessions += Math.max(shown.length, 1);
    for (const session of open) {
      const sign = sessionSignal(s, session.id, session)?.sign;
      if (sign === "needs-you") decisions++;
      if (sign === "needs-you" || sign === "tagged") needYou++;
    }
    signals.push(topRowSignal(s, ws, open));
  }
  const needSign = needYou > 0 && decisions === 0 ? "tagged" : "needs-you";
  return { sessions, needYou, needSign, signal: strongestSignal(signals) };
}
