import { describe, expect, it } from "vitest";
import type { SessionAgent, SessionAgentChoice, SessionAgents } from "../../types/claudeSession";
import { cardMoments, dockCard, type DockState } from "./dockCards";

const NOW = 1_000_000;

const agentsWith = (
  over: Partial<Record<SessionAgent, Partial<SessionAgentChoice>>> = {},
  claude_is_back_ms: number | null = null,
): SessionAgents => ({
  agents: (["claude", "codex", "antigravity"] as const).map((agent) => ({
    agent,
    is_current: false,
    installed: true,
    blocked: null,
    limited: false,
    limited_until_ms: null,
    ...over[agent],
  })),
  claude_is_back_ms,
});

const state = (over: Partial<DockState> = {}): DockState => ({
  holder: "claude",
  isRemote: false,
  asks: false,
  asked: null,
  ended: false,
  side: false,
  started: true,
  working: false,
  limit: null,
  model: "claude-opus-5-5",
  agents: agentsWith(),
  closed: [],
  now: NOW,
  ...over,
});
const kind = (over: Partial<DockState>) => dockCard(state(over))?.kind ?? null;
const limit = { until_ms: NOW + 60_000 };

describe("the card above the message box", () => {
  it("is one at a time, the most urgent one", () => {
    const all = {
      asks: true,
      asked: { to: "codex", busy: "working" },
      ended: true,
      side: true,
      limit,
    } as const;
    expect(kind(all)).toBe("question");
    expect(kind({ ...all, asks: false })).toBe("confirm");
    expect(kind({ ...all, asks: false, asked: null })).toBe("end");
    expect(kind({ side: true, limit })).toBe("side");
    expect(kind({ side: true, isRemote: true, working: true })).toBe("side");
    expect(kind({ limit })).toBe("limit");
    expect(kind({})).toBeNull();
  });

  it("asks about the switch in place of the question it was chosen in", () => {
    expect(kind({ asks: true, asked: { to: "codex", busy: "asking" } })).toBe("confirm");
  });
});

describe("the card about a usage limit", () => {
  it("offers who can go on, in their order", () => {
    expect(dockCard(state({ limit }))).toEqual({
      kind: "limit",
      key: `limit:claude::${limit.until_ms}`,
      untilMs: limit.until_ms,
      model: null,
      others: ["codex", "antigravity"],
    });
  });

  it.each<[string, Partial<SessionAgentChoice>]>([
    ["is not installed", { installed: false }],
    ["is blocked", { blocked: "AGENT_NEEDS_TRUSTED_CODE" }],
    ["is at its own limit", { limited: true, limited_until_ms: NOW + 1 }],
    ["is at its own limit without a time", { limited: true }],
  ])("leaves out one that %s", (_, over) => {
    expect(dockCard(state({ limit, agents: agentsWith({ codex: over }) }))).toMatchObject({
      others: ["antigravity"],
    });
  });

  it("offers one again whose limit is over", () => {
    const agents = agentsWith({ codex: { limited: true, limited_until_ms: NOW } });
    expect(dockCard(state({ limit, agents }))).toMatchObject({ others: ["codex", "antigravity"] });
  });

  it("does not show when nobody can go on, or before that is known", () => {
    const none = { installed: false };
    expect(kind({ limit, agents: agentsWith({ codex: none, antigravity: none }) })).toBeNull();
    expect(kind({ limit, agents: null })).toBeNull();
  });

  it("does not show once the limit is over, but without a time it does", () => {
    expect(kind({ limit: { until_ms: NOW } })).toBeNull();
    expect(kind({ limit: {} })).toBe("limit");
  });

  it("stays closed for that limit only", () => {
    const closed = [`limit:claude::${limit.until_ms}`];
    expect(kind({ limit, closed })).toBeNull();
    expect(kind({ limit: { until_ms: NOW + 90_000 }, closed })).toBe("limit");
    expect(kind({ limit, closed, holder: "codex" })).toBe("limit");
  });

  it("names the model when only that one is at its limit", () => {
    expect(dockCard(state({ limit: { ...limit, one_model: true } }))).toMatchObject({
      model: "claude-opus-5-5",
    });
  });

  it("is the same for another agent, with Claude first", () => {
    expect(dockCard(state({ holder: "codex", limit }))).toMatchObject({
      others: ["claude", "antigravity"],
    });
  });

  it("does not show on another machine or while the agent starts", () => {
    expect(kind({ limit, isRemote: true })).toBeNull();
    expect(kind({ limit, started: false })).toBeNull();
  });
});

describe("the card that leads back to Claude", () => {
  const back = { holder: "codex", agents: agentsWith({}, NOW) } as const;

  it("shows from the moment its limit is over", () => {
    expect(kind(back)).toBe("back");
    expect(kind({ ...back, now: NOW - 1 })).toBeNull();
    expect(kind({ ...back, holder: "claude" })).toBeNull();
    expect(kind({ ...back, agents: agentsWith() })).toBeNull();
  });

  it("waits until the other one does nothing", () => {
    expect(kind({ ...back, working: true })).toBeNull();
    expect(kind({ ...back, asks: true })).toBe("question");
  });

  it("does not show again after it was closed, or when Claude is at its next limit", () => {
    expect(kind({ ...back, closed: [`back:${NOW}`] })).toBeNull();
    const claude = { limited: true, limited_until_ms: NOW + 1 };
    expect(kind({ ...back, agents: agentsWith({ claude }, NOW) })).toBeNull();
  });
});

it("knows every moment at which that changes", () => {
  const agents = agentsWith({ codex: { limited: true, limited_until_ms: 3 } }, 2);
  expect(cardMoments({ until_ms: 1 }, agents)).toEqual([1, 2, 3]);
  expect(cardMoments(null, null)).toEqual([]);
});
