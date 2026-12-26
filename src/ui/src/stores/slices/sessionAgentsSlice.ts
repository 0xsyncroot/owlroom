import type { StateCreator } from "zustand";
import type {
  LiveClaudeSession,
  SessionAgent,
  SessionAgentBusy,
  SessionAgents,
} from "../../types/claudeSession";
import type { AppState } from "../useAppStore";

/** Somebody chose `to` while the agent of the session had something to do. */
export interface AskedSwitch {
  to: SessionAgent;
  busy: SessionAgentBusy;
}

/** Who holds each session, and what is on screen about going to another agent.
 *  Keyed by chat session id. Only the choice itself is saved, by the host. */
export interface SessionAgentsSlice {
  /** The last one known, for when nothing runs. Missing: Claude. */
  sessionHolders: Record<string, SessionAgent>;
  /** The last answer of `get_session_agents`. */
  sessionAgents: Record<string, SessionAgents>;
  /** Waits for a person: the agent has something to do. */
  sessionSwitchAsked: Record<string, AskedSwitch>;
  /** Until this one has started. */
  sessionHandOvers: Record<string, SessionAgent>;
  /** Cards about a usage limit that were closed, see `dockCards.ts`. */
  sessionCardsClosed: Record<string, string[]>;

  setSessionAgents: (sessionId: string, agents: SessionAgents) => void;
  setSessionHolder: (sessionId: string, agent: SessionAgent) => void;
  setSessionSwitchAsked: (sessionId: string, asked: AskedSwitch | null) => void;
  setSessionHandOver: (sessionId: string, to: SessionAgent | null) => void;
  closeSessionCard: (sessionId: string, card: string) => void;
  /** The limit is over: a card about the next one is news again, also when it
   *  names no time and so looks the same. */
  forgetClosedLimits: (sessionId: string) => void;
}

function without<T>(record: Record<string, T>, id: string): Record<string, T> {
  if (!(id in record)) return record;
  const { [id]: _, ...others } = record;
  return others;
}

export const createSessionAgentsSlice: StateCreator<AppState, [], [], SessionAgentsSlice> = (set) => ({
  sessionHolders: {},
  sessionAgents: {},
  sessionSwitchAsked: {},
  sessionHandOvers: {},
  sessionCardsClosed: {},

  setSessionAgents: (sessionId, agents) =>
    set((s) => {
      const holder = agents.agents.find((choice) => choice.is_current)?.agent;
      return {
        sessionAgents: { ...s.sessionAgents, [sessionId]: agents },
        ...(holder && { sessionHolders: { ...s.sessionHolders, [sessionId]: holder } }),
      };
    }),
  setSessionHolder: (sessionId, agent) =>
    set((s) => ({ sessionHolders: { ...s.sessionHolders, [sessionId]: agent } })),
  setSessionSwitchAsked: (sessionId, asked) =>
    set((s) => ({
      sessionSwitchAsked: asked
        ? { ...s.sessionSwitchAsked, [sessionId]: asked }
        : without(s.sessionSwitchAsked, sessionId),
    })),
  setSessionHandOver: (sessionId, to) =>
    set((s) => ({
      sessionHandOvers: to
        ? { ...s.sessionHandOvers, [sessionId]: to }
        : without(s.sessionHandOvers, sessionId),
    })),
  closeSessionCard: (sessionId, card) =>
    set((s) => {
      const closed = s.sessionCardsClosed[sessionId] ?? [];
      return closed.includes(card)
        ? s
        : { sessionCardsClosed: { ...s.sessionCardsClosed, [sessionId]: [...closed, card] } };
    }),
  forgetClosedLimits: (sessionId) =>
    set((s) => {
      const closed = s.sessionCardsClosed[sessionId] ?? [];
      const kept = closed.filter((card) => !card.startsWith("limit:"));
      return kept.length === closed.length
        ? s
        : { sessionCardsClosed: { ...s.sessionCardsClosed, [sessionId]: kept } };
    }),
});

/** The holders after news of sessions that run. */
export function withHolders(
  known: Record<string, SessionAgent>,
  running: readonly LiveClaudeSession[],
): Record<string, SessionAgent> {
  let next = known;
  for (const { chat_session_id: id, agent = "claude" } of running) {
    if ((next[id] ?? "claude") !== agent) next = { ...next, [id]: agent };
  }
  return next;
}

/** Whose session it is. */
export const selectSessionAgent =
  (sessionId: string | null) =>
  (s: Pick<AppState, "claudeSessions" | "sessionHolders">): SessionAgent => {
    if (sessionId === null) return "claude";
    const live = s.claudeSessions[sessionId];
    return live ? (live.agent ?? "claude") : (s.sessionHolders[sessionId] ?? "claude");
  };
