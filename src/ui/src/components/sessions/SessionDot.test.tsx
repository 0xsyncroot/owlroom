// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { ClaudeWaiting } from "../../types/claudeSession";
import type { Workspace } from "../../types/workspace";
import { makeEntry } from "../claude-session/testing";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { SessionDot } from "./SessionDot";
import { projectSignal, topRowSignal } from "./sessionRowState";

const chat = (id: string, over: Partial<ChatSession> = {}) =>
  ({ id, workspace_id: "w1", status: "Active", agent_status: "Idle", ...over }) as ChatSession;
const workspace = (over: Partial<Workspace> = {}) =>
  ({ id: "w1", repository_id: "r1", status: "Active", agent_status: "Idle", ...over }) as Workspace;
const waiting = (reason: ClaudeWaiting["reason"], detail: string | null = null): ClaudeWaiting => ({
  reason,
  detail,
  since_ms: 5,
});
const mai = { name: "Mai", role: "BA" };
const live = (...entries: Parameters<typeof makeEntry>[0][]) =>
  Object.fromEntries(entries.map((e, i) => [`s${i + 1}`, makeEntry({ chat_session_id: `s${i + 1}`, workspace_id: "w1", ...e })]));

beforeEach(() =>
  useAppStore.setState({
    workspaces: [workspace()],
    sessionsByWorkspace: { w1: [chat("s1"), chat("s2")] },
    claudeSessions: {},
    claudeSessionEnds: {},
    claudeTagged: {},
    claudeSeenDone: {},
    unreadCompletions: new Set(),
    liveAgentTasks: {},
    subagentRuns: {},
  }),
);
afterEach(cleanupUi);

/** The colour and the words of the dot of s1, or null. */
async function dotOf(state: Partial<AppState>, ids = "s1") {
  useAppStore.setState(state);
  const { container } = await renderUi(<SessionDot sessionIds={ids} />);
  const dot = container.querySelector<HTMLElement>("[data-sign]");
  return dot && [dot.dataset.sign, dot.getAttribute("aria-label")];
}

describe("the dot of a session", () => {
  it("tells what Claude left running when its turn is over", async () => {
    const say = async (over: Parameters<typeof makeEntry>[0], seen: Record<string, number> = {}) => {
      const found = await dotOf({ claudeSessions: live(over), claudeSeenDone: seen });
      await cleanupUi();
      return found;
    };
    const done = { state: "idle", waiting: waiting("done") } as const;
    const servers = { ...done, in_background: { helpers: 0, commands: 3 } };
    // Its helpers still work, whether or not somebody read the answer.
    expect(await say({ ...done, in_background: { helpers: 1, commands: 2 } })).toEqual([
      "running",
      "Running: 1 subagent working",
    ]);
    // Servers may run for days: the answer is news, and after that a ring.
    expect(await say(servers)).toEqual(["done", "Done"]);
    expect(await say(servers, { s1: 5 })).toEqual([
      "background",
      "3 commands running in the background",
    ]);
    const asks = { ...servers, waiting: waiting("question", "Which rate?") };
    expect((await say(asks))?.[0]).toBe("needs-you");
    // An older machine doesn't say, and nothing else is told for it.
    expect(await say(done, { s1: 5 })).toBeNull();
  });

  it("says each state in words", async () => {
    const say = async (entry: Parameters<typeof makeEntry>[0]) => {
      const found = await dotOf({ claudeSessions: live(entry) });
      await cleanupUi();
      return found;
    };
    expect(await say({ state: "running", waiting: null })).toEqual(["running", "Running"]);
    expect(await say({ state: "idle", waiting: waiting("done") })).toEqual(["done", "Done"]);
    expect(await say({ state: "idle", waiting: waiting("confirm", "Bash: npm test") })).toEqual([
      "needs-you",
      "Needs you: Wants to run: npm test",
    ]);
    expect(await say({ state: "idle", waiting: waiting("question", "Which rate?") })).toEqual([
      "needs-you",
      "Needs you: Which rate?",
    ]);
    // Somebody else is tagged: they are told, and here is no news.
    expect(await say({ state: "idle", waiting: null, waiting_for: [mai] })).toBeNull();
    expect(await say({ state: "idle", waiting: waiting("failed", "Rate limit") })).toEqual([
      "failed",
      "Failed: Rate limit",
    ]);
    expect(await say({ state: "idle", waiting: null })).toBeNull();
  });

  it("puts red before yellow, purple, grey and blue", async () => {
    const all = live(
      { state: "idle", waiting: waiting("done") },
      { state: "running", waiting: null },
      { state: "running", waiting: null },
      { state: "idle", waiting: waiting("plan"), waiting_for: [mai] },
      { state: "idle", waiting: waiting("failed") },
    );
    const signs = [];
    for (const ids of ["s1", "s1,s2", "s1,s2,s3", "s1,s2,s3,s4", "s1,s2,s3,s4,s5"]) {
      signs.push((await dotOf({ claudeSessions: all, claudeTagged: { s3: "w1" } }, ids))?.[0]);
      await cleanupUi();
    }
    expect(signs).toEqual(["done", "running", "tagged", "needs-you", "failed"]);
  });

  it("is red when Claude ended with a code, not when it was closed", async () => {
    expect(await dotOf({ claudeSessionEnds: { s1: { kind: "exited", code: 3 } } })).toEqual([
      "failed",
      "Failed: Claude stopped with code 3",
    ]);
    await cleanupUi();
    expect(await dotOf({ claudeSessionEnds: { s1: { kind: "exited", code: null } } })).toBeNull();
  });

  it("is purple for the person who is tagged, until they look", async () => {
    expect(await dotOf({ claudeTagged: { s1: "w1" } })).toEqual(["tagged", "You are tagged here"]);
    await actUi(() => useAppStore.setState({ claudeTagged: {} }));
    await vi.waitFor(() => expect(document.querySelector("[data-sign]")).toBeNull());
  });

  it("is blue until the end of the turn was seen, and again after the next one", async () => {
    const end = (since_ms: number) =>
      live({ state: "idle", waiting: { ...waiting("done"), since_ms } });
    expect(await dotOf({ claudeSessions: end(5) })).toEqual(["done", "Done"]);
    const dot = () => document.querySelector("[data-sign]");
    await actUi(() => useAppStore.getState().markClaudeDoneSeen("s1"));
    await vi.waitFor(() => expect(dot()).toBeNull());
    await actUi(() => useAppStore.setState({ claudeSessions: end(9) }));
    await vi.waitFor(() => expect(dot()).not.toBeNull());
  });
});

describe("a row that stands for more", () => {
  const state = () => useAppStore.getState();

  it("counts what is known for the folder, unless it belongs to a row below", () => {
    const busy = workspace({ agent_status: "Running" });
    expect(topRowSignal(state(), busy, [chat("s1")])).toEqual({ sign: "running" });
    const other = chat("s2", { agent_status: "Running" });
    expect(topRowSignal(state(), busy, [chat("s1")], [other])).toBeNull();
    expect(topRowSignal(state(), workspace({ agent_status: "Compacting" }), [other])).toEqual({
      sign: "running",
      compacting: true,
    });
    expect(topRowSignal(state(), workspace({ agent_status: { Error: "no key" } }), [])).toEqual({
      sign: "failed",
      reason: "no key",
    });
  });

  it("gives a project the most urgent dot of its open sessions", () => {
    useAppStore.setState({
      workspaces: [workspace(), workspace({ id: "w2" }), workspace({ id: "w3", repository_id: "r2" })],
      sessionsByWorkspace: {
        w1: [chat("s1", { agent_status: "Running" }), chat("x", { status: "Archived", needs_attention: true })],
        w3: [chat("s3", { needs_attention: true })],
      },
      unreadCompletions: new Set(["w2"]),
    });
    expect(projectSignal(state(), "r1")).toEqual({ sign: "running" });
    expect(projectSignal(state(), "r2")?.sign).toBe("needs-you");
    expect(projectSignal(state(), "r3")).toBeNull();
  });
});
