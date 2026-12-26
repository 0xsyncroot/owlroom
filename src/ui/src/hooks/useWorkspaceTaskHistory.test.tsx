// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatSession } from "../types/chat";

const service = vi.hoisted(() => ({
  loadCompletedTurns: vi.fn(async (_id: string): Promise<unknown[]> => []),
  listChatSessions: vi.fn(async (): Promise<unknown[]> => []),
  getSubagentRuns: vi.fn(async (_id: string): Promise<unknown[]> => []),
}));
vi.mock("../services/tauri", async (original) => ({
  ...(await original<object>()),
  loadCompletedTurns: service.loadCompletedTurns,
  listChatSessions: service.listChatSessions,
}));
vi.mock("../services/tauri/subagentRuns", async (original) => ({
  ...(await original<object>()),
  getSubagentRuns: service.getSubagentRuns,
}));

import { useAppStore } from "../stores/useAppStore";
import { PACE_MS } from "./usePacedStore";
import { useWorkspaceTaskHistory } from "./useWorkspaceTaskHistory";

const COUNT = 12;
const session = (i: number): ChatSession =>
  ({
    id: `s${i}`,
    workspace_id: "w",
    name: `Work ${i}`,
    sort_order: i,
    status: "Active",
    agent_status: "Idle",
    turn_count: 0,
  }) as ChatSession;

function History({ active }: { active: string }) {
  useWorkspaceTaskHistory("w", active);
  return null;
}

let root: Root;
const show = (active: string) => act(async () => root.render(<History active={active} />));
/** Long enough for a list that is told of changes only now and then. */
const settle = () => act(async () => vi.advanceTimersByTimeAsync(PACE_MS * 2));
const asked = () => {
  const ids = service.loadCompletedTurns.mock.calls.map(([id]) => id);
  expect(service.getSubagentRuns.mock.calls.map(([id]) => id)).toEqual(ids);
  return ids;
};
const change = (id: string, news: Partial<ChatSession>) =>
  act(async () => useAppStore.getState().updateChatSession(id, news));

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
  useAppStore.setState({
    sessionsByWorkspace: { w: Array.from({ length: COUNT }, (_, i) => session(i)) },
    subagentRuns: {},
  });
  root = createRoot(document.createElement("div"));
  await show("s0");
  await settle();
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
  vi.clearAllMocks();
});

describe("the tasks of the other sessions", () => {
  it("are asked for once, without those of the session on screen", () => {
    expect(asked().sort()).toEqual(
      Array.from({ length: COUNT - 1 }, (_, i) => `s${i + 1}`).sort(),
    );
  });

  it("are asked for again only where a session began or ended a turn", async () => {
    service.loadCompletedTurns.mockClear();
    service.getSubagentRuns.mockClear();
    await change("s3", { agent_status: "Running" });
    await settle();
    expect(asked()).toEqual(["s3"]);
    await change("s3", { agent_status: "Idle", turn_count: 1 });
    await change("s5", { name: "Another name" });
    await settle();
    expect(asked()).toEqual(["s3", "s3"]);
  });

  it("are asked for when the person leaves a session", async () => {
    service.loadCompletedTurns.mockClear();
    service.getSubagentRuns.mockClear();
    await show("s4");
    await settle();
    expect(asked()).toEqual(["s0"]);
    await show("s0");
    await settle();
    expect(asked()).toEqual(["s0", "s4"]);
  });

  it("are not asked for where nothing is stored, until something may be", async () => {
    const list = Array.from({ length: COUNT }, (_, i) => ({ ...session(i), has_turns: i === 2 }));
    await act(async () => root.unmount());
    vi.clearAllMocks();
    useAppStore.setState({ sessionsByWorkspace: { w: list }, claudeSessions: { s5: {} as never } });
    root = createRoot(document.createElement("div"));
    await show("s0");
    await settle();
    expect(asked()).toEqual(["s2"]);
    // Claude keeps its own turns; another agent stores them.
    await change("s5", { agent_status: "Running" });
    await change("s6", { agent_status: "Running" });
    await settle();
    expect(asked()).toEqual(["s2", "s6"]);
    await change("s6", { agent_status: "Idle" });
    await show("s1");
    await settle();
    expect(asked()).toEqual(["s2", "s6", "s6", "s0"]);
    useAppStore.setState({ claudeSessions: {} });
  });

  it("are asked for again after it failed", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    service.loadCompletedTurns.mockClear();
    service.loadCompletedTurns.mockRejectedValueOnce(new Error("busy"));
    await change("s3", { agent_status: "Running" });
    await settle();
    await change("s7", { agent_status: "Running" });
    await settle();
    expect(service.loadCompletedTurns.mock.calls.map(([id]) => id)).toEqual(["s3", "s3", "s7"]);
  });

  it("does not ask for all at the same time", async () => {
    let now = 0;
    let most = 0;
    service.loadCompletedTurns.mockImplementation(async () => {
      most = Math.max(most, ++now);
      await new Promise((done) => setTimeout(done, 10));
      now -= 1;
      return [];
    });
    await act(async () => root.unmount());
    root = createRoot(document.createElement("div"));
    await show("s0");
    await settle();
    expect(most).toBe(4);
    expect(now).toBe(0);
    service.loadCompletedTurns.mockImplementation(async () => []);
  });

  it("change nothing in the store when they are the same", async () => {
    const before = useAppStore.getState();
    await act(async () => before.reloadSubagentRuns(null, "s3"));
    expect(useAppStore.getState()).toBe(before);
  });
});
