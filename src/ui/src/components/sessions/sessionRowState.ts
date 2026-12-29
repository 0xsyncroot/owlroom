import type { AppState } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { ClaudeWaiting, SessionAgent } from "../../types/claudeSession";
import type { AgentStatus } from "../../types/workspace";
import { isAgentBusy } from "../../utils/agentStatus";
import { sessionHasLiveAgents } from "../../utils/liveAgentTasks";
import { claudeNeedsYou } from "../claude-session/claudeStatus";

/** The dots a session can have, the most urgent first. */
export const SESSION_SIGNS = [
  "failed",
  "needs-you",
  "tagged",
  "running",
  "done",
  "background",
] as const;
export type SessionSign = (typeof SESSION_SIGNS)[number];

/** What the dot of a session says. Plain data, so that a row can compare it. */
export type SessionSignal =
  /** `agent`: which one ended, unless it was Claude. */
  | { sign: "failed"; reason: string | null; code?: number; agent?: SessionAgent }
  | { sign: "needs-you"; ask: Pick<ClaudeWaiting, "reason" | "detail"> }
  /** This person is tagged there. Who else is tagged is no news for them. */
  | { sign: "tagged" }
  /** `helpers`: the turn is over, and only that many helpers still work. */
  | { sign: "running"; compacting?: true; helpers?: number }
  | { sign: "done" }
  /** Nobody works, but this many commands were left running. */
  | { sign: "background"; commands: number };

type Known = Pick<
  AppState,
  | "claudeSessions"
  | "claudeSessionEnds"
  | "claudeTagged"
  | "claudeSeenDone"
  | "liveAgentTasks"
  | "subagentRuns"
> &
  Partial<Pick<AppState, "sessionHolders">>;
type SessionOf = Pick<ChatSession, "id" | "agent_status" | "needs_attention" | "attention_kind">;

function failure(s: Known, id: string): SessionSignal | null {
  const live = s.claudeSessions[id];
  if (live) {
    return live.waiting?.reason === "failed" && live.state !== "running"
      ? { sign: "failed", reason: live.waiting.detail }
      : null;
  }
  const end = s.claudeSessionEnds[id];
  if (end?.kind === "error") return { sign: "failed", reason: end.message };
  if (end?.kind !== "exited" || !end.code) return null;
  const agent = s.sessionHolders?.[id] ?? "claude";
  return { sign: "failed", reason: null, code: end.code, ...(agent !== "claude" && { agent }) };
}

/** What one session tells a person who doesn't look at it; null when that is
 *  nothing. `session` may be missing: a machine lists only what it shares. */
export function sessionSignal(s: Known, id: string, session?: SessionOf): SessionSignal | null {
  const failed = failure(s, id);
  if (failed) return failed;

  const live = s.claudeSessions[id];
  const { waiting } = live ?? {};
  if (live) {
    if (waiting && claudeNeedsYou(waiting)) {
      return { sign: "needs-you", ask: { reason: waiting.reason, detail: waiting.detail } };
    }
  } else if (session?.needs_attention) {
    const reason = session.attention_kind === "Plan" ? "plan" : "question";
    return { sign: "needs-you", ask: { reason, detail: null } };
  }

  if (id in s.claudeTagged) return { sign: "tagged" };

  const busy = live
    ? live.state === "running"
    : !!session && (isAgentBusy(session.agent_status) || sessionHasLiveAgents(s, id));
  if (busy) return { sign: "running" };
  const { helpers = 0, commands = 0 } = live?.in_background ?? {};
  if (helpers > 0) return { sign: "running", helpers };
  // Claude says "done" until it works again. It is news until it was read.
  const unread = waiting?.reason === "done" && s.claudeSeenDone[id] !== waiting.since_ms;
  if (unread) return { sign: "done" };
  return commands > 0 ? { sign: "background", commands } : null;
}

/** The signal that matters most, for a row that stands for several sessions. */
export function strongestSignal(signals: readonly (SessionSignal | null)[]): SessionSignal | null {
  for (const sign of SESSION_SIGNS) {
    const found = signals.find((signal) => signal?.sign === sign);
    if (found) return found;
  }
  return null;
}

type WorkspaceOf = { id: string; agent_status: AgentStatus };

/** What is only known for all the sessions of a folder. */
function wholeSignal(s: Pick<AppState, "unreadCompletions">, ws: WorkspaceOf): SessionSignal | null {
  if (typeof ws.agent_status === "object") return { sign: "failed", reason: ws.agent_status.Error };
  if (ws.agent_status === "Compacting") return { sign: "running", compacting: true };
  if (isAgentBusy(ws.agent_status)) return { sign: "running" };
  return s.unreadCompletions.has(ws.id) ? { sign: "done" } : null;
}

/**
 * The signal of a top row. It stands for `shown`: its main session, or all of
 * them while the others are folded in. What is only known for the whole counts
 * too, unless it belongs to one of the `others`, which have a row of their own.
 */
export function topRowSignal(
  s: Known & Pick<AppState, "unreadCompletions">,
  workspace: WorkspaceOf,
  shown: readonly SessionOf[],
  others: readonly SessionOf[] = [],
): SessionSignal | null {
  const own = strongestSignal(shown.map((session) => sessionSignal(s, session.id, session)));
  const whole = wholeSignal(s, workspace);
  const elsewhere =
    !!whole && others.some((session) => sessionSignal(s, session.id, session)?.sign === whole.sign);
  if (!whole || elsewhere) return own;
  // Of the same thing the folder tells that the session is compacting.
  return whole.sign === "running" && whole.compacting && own?.sign === "running"
    ? whole
    : strongestSignal([own, whole]);
}

/** The most urgent signal of a project's sessions, for its folded row. */
export function projectSignal(
  s: Known & Pick<AppState, "unreadCompletions" | "workspaces" | "sessionsByWorkspace">,
  repositoryId: string,
): SessionSignal | null {
  const signals = s.workspaces
    .filter((ws) => ws.repository_id === repositoryId && ws.status === "Active")
    .map((ws) =>
      topRowSignal(
        s,
        ws,
        (s.sessionsByWorkspace[ws.id] ?? []).filter((session) => session.status === "Active"),
      ),
    );
  return strongestSignal(signals);
}
