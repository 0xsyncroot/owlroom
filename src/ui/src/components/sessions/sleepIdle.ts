import i18n from "../../i18n";
import { getClaudeOverview } from "../../services/tauri/claudeTeam";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { isTerminalBackgroundTaskStatus } from "../../types/backgroundTaskStatus";
import { subagentSessionKey } from "../../types/subagent";
import type { Workspace } from "../../types/workspace";
import { sessionHasLiveAgents } from "../../utils/liveAgentTasks";
import { LOCAL_VIEWER } from "../../types/claudeSession";
import { otherViewers } from "../claude-session/people";
import { putToSleep } from "../sidebar/useWorkspaceSleep";
import { topRowSignal } from "./sessionRowState";

/** Enough to be quick, few enough that ending them doesn't slow the rest. */
const AT_ONCE = 4;

export interface IdleWorkspace {
  id: string;
  /** Those that have Claude running, so whose memory comes free. */
  sessions: string[];
}

function isWritten(s: AppState, id: string): boolean {
  return (
    !!s.chatDrafts[id]?.trim() ||
    (s.pendingAttachmentsBySession[id]?.length ?? 0) > 0 ||
    (s.composerDocRefs[id]?.length ?? 0) > 0 ||
    (s.claudePendingPrompts[id]?.length ?? 0) > 0 ||
    (s.queuedMessages[id]?.length ?? 0) > 0
  );
}

function hasBackground(s: AppState, id: string): boolean {
  return (
    !!s.claudeSessions[id]?.step ||
    !!s.claudeOverviews[id]?.tasks.some((task) => task.status === "running") ||
    sessionHasLiveAgents(s, id) ||
    id in s.runningSetupScripts ||
    !!s.agentBackgroundTasksBySessionId[id]?.some(
      (task) => !isTerminalBackgroundTaskStatus(task.task_status),
    ) ||
    !!s.childRuns[subagentSessionKey(null, id)]?.some((run) => run.status === "running")
  );
}

/** Somebody else looks at it or is asked there, or a lead has it or waits for it. */
function isOthers(s: AppState, session: ChatSession): boolean {
  const live = s.claudeSessions[session.id];
  return (
    session.is_lead === true ||
    !!session.parent_session_id ||
    (!!live && (otherViewers(live, LOCAL_VIEWER).length > 0 || !!live.waiting_for?.length))
  );
}

function isIdle(s: AppState, ws: Workspace, sessions: readonly ChatSession[]): boolean {
  return (
    topRowSignal(s, ws, sessions) === null &&
    Object.keys(s.workspaceTerminalCommands[ws.id] ?? {}).length === 0 &&
    !s.factories.some((factory) => factory.lead_workspace_id === ws.id) &&
    !Object.values(s.tasksByFactory).some((tasks) => tasks.some((t) => t.workspace_id === ws.id)) &&
    !sessions.some(
      (session) =>
        isOthers(s, session) ||
        isWritten(s, session.id) ||
        hasBackground(s, session.id) ||
        s.claudeRestarting[session.id],
    )
  );
}

/**
 * The workspaces "Sleep idle sessions" takes: Claude runs in them, and nobody
 * would miss it. A session is idle when it has no dot. What this window can't
 * know yet, like the sessions of a workspace that are still loading, counts
 * as in use.
 */
export function idleWorkspaces(s: AppState, repoId?: string): IdleWorkspace[] {
  const running = new Map<string, string[]>();
  for (const [id, live] of Object.entries(s.claudeSessions)) {
    if (live.connectionId !== null || live.resting) continue;
    running.set(live.workspace_id, [...(running.get(live.workspace_id) ?? []), id]);
  }
  const found: IdleWorkspace[] = [];
  for (const ws of s.workspaces) {
    const live = running.get(ws.id);
    if (!live || (repoId && ws.repository_id !== repoId)) continue;
    if (ws.status !== "Active" || ws.sleeping || ws.remote_connection_id || !ws.worktree_path) continue;
    if (ws.id === s.selectedWorkspaceId || !s.sessionsLoadedByWorkspace[ws.id]) continue;
    const sessions = (s.sessionsByWorkspace[ws.id] ?? []).filter((c) => c.status === "Active");
    if (!live.every((id) => sessions.some((c) => c.id === id))) continue;
    if (isIdle(s, ws, sessions)) found.push({ id: ws.id, sessions: live });
  }
  return found;
}

export function countIdle(s: AppState, repoId?: string): number {
  return idleWorkspaces(s, repoId).reduce((sum, ws) => sum + ws.sessions.length, 0);
}

/** What Claude left running is told to a window only for the session that is
 *  open, so ask. No answer counts as a yes. */
async function leftSomething(sessionId: string): Promise<boolean> {
  try {
    const { tasks } = await getClaudeOverview(sessionId);
    return tasks.some((task) => task.status === "running");
  } catch {
    return true;
  }
}

/** Put them all to sleep and say how many sessions that were. */
export async function sleepIdle(repoId?: string): Promise<void> {
  const waiting = idleWorkspaces(useAppStore.getState(), repoId);
  let asleep = 0;
  let failure: unknown = null;
  const work = async () => {
    for (let next = waiting.shift(); next; next = waiting.shift()) {
      const { id } = next;
      if ((await Promise.all(next.sessions.map(leftSomething))).some(Boolean)) continue;
      // Meanwhile it may have got work, or somebody opened it.
      const now = idleWorkspaces(useAppStore.getState(), repoId).find((ws) => ws.id === id);
      if (!now) continue;
      try {
        if (await putToSleep(id)) asleep += now.sessions.length;
      } catch (error) {
        failure ??= error;
      }
    }
  };
  await Promise.all(Array.from({ length: AT_ONCE }, work));
  const { addToast } = useAppStore.getState();
  if (failure !== null) addToast(i18n.t("sidebar:sleep_workspace_failed", { error: String(failure) }));
  addToast(
    asleep > 0
      ? i18n.t("sidebar:sleep_idle_done", { count: asleep })
      : i18n.t("sidebar:sleep_idle_none"),
  );
}
