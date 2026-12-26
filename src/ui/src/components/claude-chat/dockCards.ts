import type { AskedSwitch } from "../../stores/slices/sessionAgentsSlice";
import type { ClaudeLimit } from "../../types/claudeChat";
import type { SessionAgent, SessionAgentChoice, SessionAgents } from "../../types/claudeSession";

/** What the place above the message box has to choose from. */
export interface DockState {
  holder: SessionAgent;
  /** Sessions of another machine are not handed over from here. */
  isRemote: boolean;
  /** The agent asks something, in the chat or in its terminal. */
  asks: boolean;
  /** A person chose another agent while this one had something to do. */
  asked: AskedSwitch | null;
  /** How the agent ended is to be shown. */
  ended: boolean;
  /** A person asked something on the side, and has not closed it. */
  side: boolean;
  /** The agent is there and takes messages. */
  started: boolean;
  working: boolean;
  limit: ClaudeLimit | null;
  model: string | null;
  agents: SessionAgents | null;
  /** The keys of the cards that a person closed. */
  closed: readonly string[];
  now: number;
}

export type DockCard =
  | { kind: "question" }
  | { kind: "confirm"; asked: AskedSwitch }
  | { kind: "end" }
  | { kind: "side" }
  | { kind: "limit"; key: string; untilMs: number | null; model: string | null; others: SessionAgent[] }
  | { kind: "back"; key: string };

const isPast = (ms: number | null | undefined, now: number) => ms != null && ms <= now;

/** Whether the agent said that it takes no more for now, in any session. */
const isLimited = (choice: SessionAgentChoice, now: number) =>
  choice.limited && !isPast(choice.limited_until_ms, now);

/** Every moment after which another card may show. */
export function cardMoments(limit: ClaudeLimit | null, agents: SessionAgents | null): number[] {
  return [
    limit?.until_ms,
    agents?.claude_is_back_ms,
    ...(agents?.agents.map((choice) => choice.limited_until_ms) ?? []),
  ].filter((ms) => ms != null);
}

/** One card at a time, the most urgent one. */
export function dockCard(s: DockState): DockCard | null {
  // Who chose another agent in the middle of a question has seen it. One that
  // comes up later goes first.
  if (s.asks && s.asked?.busy !== "asking") return { kind: "question" };
  if (s.asked) return { kind: "confirm", asked: s.asked };
  if (s.ended) return { kind: "end" };
  if (s.side) return { kind: "side" };
  if (s.isRemote || !s.started) return null;
  return limitCard(s) ?? backCard(s);
}

function limitCard({ holder, limit, model, agents, closed, now }: DockState): DockCard | null {
  if (!limit || !agents || isPast(limit.until_ms, now)) return null;
  const untilMs = limit.until_ms ?? null;
  const only = limit.one_model ? model : null;
  const key = `limit:${holder}:${only ?? ""}:${untilMs ?? ""}`;
  const others = agents.agents
    .filter((choice) => choice.agent !== holder)
    .filter((choice) => choice.installed && !choice.blocked && !isLimited(choice, now))
    .map((choice) => choice.agent);
  if (others.length === 0 || closed.includes(key)) return null;
  return { kind: "limit", key, untilMs, model: only, others };
}

function backCard({ holder, working, agents, closed, now }: DockState): DockCard | null {
  if (holder === "claude" || working || !agents) return null;
  if (!isPast(agents.claude_is_back_ms, now)) return null;
  const claude = agents.agents.find((choice) => choice.agent === "claude");
  // It reached the next limit meanwhile, in another session.
  if (!claude?.installed || isLimited(claude, now)) return null;
  const key = `back:${agents.claude_is_back_ms}`;
  return closed.includes(key) ? null : { kind: "back", key };
}
