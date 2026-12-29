// @vitest-environment happy-dom

import { beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { getClaudeOverview } from "../../services/tauri/claudeTeam";
import { sleepWorkspace } from "../../services/tauri";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { ChatSession, StoredAttachment } from "../../types/chat";
import type { ClaudeOverview } from "../../types/claudeOverview";
import type { Factory } from "../../types/factory";
import type { Workspace } from "../../types/workspace";
import { makeEntry } from "../claude-session/testing";
import { countIdle, idleWorkspaces, sleepIdle } from "./sleepIdle";

vi.mock("../../services/tauri", async (real) => ({
  ...(await real<typeof import("../../services/tauri")>()),
  sleepWorkspace: vi.fn(),
}));
vi.mock("../../services/tauri/claudeTeam", async (real) => ({
  ...(await real<typeof import("../../services/tauri/claudeTeam")>()),
  getClaudeOverview: vi.fn(),
}));

const NOTHING: ClaudeOverview = { tasks: [], finished: 0, failed: 0, files: [] };
const SERVER: ClaudeOverview = {
  ...NOTHING,
  tasks: [
    { id: "t", kind: "command", title: "bun dev", started_ms: 1, ended_ms: null, status: "running", entry_id: null },
  ],
};
const chat = (id: string, ws: string, over: Partial<ChatSession> = {}) =>
  ({ id, workspace_id: ws, status: "Active", agent_status: "Idle", ...over }) as ChatSession;
const folder = (id: string, over: Partial<Workspace> = {}) =>
  ({
    id,
    repository_id: "r1",
    status: "Active",
    agent_status: "Idle",
    worktree_path: `/w/${id}`,
    remote_connection_id: null,
    ...over,
  }) as Workspace;
const idle = (id: string, ws: string, over: Parameters<typeof makeEntry>[0] = {}) =>
  makeEntry({ chat_session_id: id, workspace_id: ws, state: "idle", waiting: null, viewers: [], step: null, ...over });

/** w1 has an idle s1 and an s2 that isn't running; w2 of another project has s3. */
beforeEach(() => {
  vi.mocked(sleepWorkspace).mockReset().mockResolvedValue(undefined);
  vi.mocked(getClaudeOverview).mockReset().mockResolvedValue(NOTHING);
  useAppStore.setState({
    ...useAppStore.getInitialState(),
    selectedWorkspaceId: null,
    workspaces: [folder("w1"), folder("w2", { repository_id: "r2" })],
    sessionsByWorkspace: { w1: [chat("s1", "w1"), chat("s2", "w1")], w2: [chat("s3", "w2")] },
    sessionsLoadedByWorkspace: { w1: true, w2: true },
    claudeSessions: { s1: idle("s1", "w1"), s3: idle("s3", "w2") },
  });
});

const chosen = (change: Partial<AppState> = {}) => {
  useAppStore.setState(change);
  return idleWorkspaces(useAppStore.getState(), "r1").map((ws) => ws.id);
};
const s1 = (over: Parameters<typeof makeEntry>[0]) => ({ claudeSessions: { s1: idle("s1", "w1", over) } });

describe("what 'Sleep idle sessions' takes", () => {
  it("takes the idle ones of a project, or of all, and counts those with Claude running", () => {
    expect(chosen()).toEqual(["w1"]);
    expect(countIdle(useAppStore.getState(), "r1")).toBe(1);
    expect(countIdle(useAppStore.getState())).toBe(2);
  });

  const waiting = (reason: "confirm" | "done" | "failed") => ({ reason, detail: null, since_ms: 5 });
  const mai = { name: "Mai", role: "BA" };
  const left: [string, () => Partial<AppState>][] = [
    ["it works", () => s1({ state: "running" })],
    ["another of its sessions works", () => ({
      claudeSessions: { s1: idle("s1", "w1"), s2: idle("s2", "w1", { state: "running" }) },
    })],
    ["a command it left behind still runs", () => s1({ in_background: { helpers: 0, commands: 1 } })],
    ["it waits for a decision", () => s1({ waiting: waiting("confirm") })],
    ["it waits for a person", () => s1({ waiting_for: [mai] })],
    ["it finished and nobody has seen it", () => s1({ waiting: waiting("done") })],
    ["it failed", () => s1({ waiting: waiting("failed") })],
    ["there is unsent text", () => ({ chatDrafts: { s2: "and then" } })],
    ["there are files attached", () => ({
      pendingAttachmentsBySession: { s1: [{ id: "f" } as StoredAttachment] },
    })],
    ["somebody else looks at it", () => s1({ viewers: [{ id: "c2", ...mai }] })],
    ["it is the open one", () => ({ selectedWorkspaceId: "w1" })],
    ["it is a lead", () => ({
      sessionsByWorkspace: { w1: [chat("s1", "w1", { is_lead: true })] },
    })],
    ["a lead opened it", () => ({
      sessionsByWorkspace: { w1: [chat("s1", "w1", { parent_session_id: "lead" })] },
    })],
    ["it leads a factory", () => ({ factories: [{ lead_workspace_id: "w1" } as Factory] })],
    ["Claude left something running", () => ({ claudeOverviews: { s1: SERVER } })],
    ["a command runs in its terminal", () => ({ workspaceTerminalCommands: { w1: { 3: "bun dev" } } })],
    ["it is on another machine", () => ({
      ...s1({ connectionId: "c1" }),
      workspaces: [folder("w1", { remote_connection_id: "c1" })],
    })],
    ["it sleeps already", () => ({ workspaces: [folder("w1", { sleeping: true })] })],
    ["Claude doesn't run", () => ({ claudeSessions: {} })],
    ["it rests", () => s1({ resting: true })],
    ["its sessions aren't known yet", () => ({ sessionsLoadedByWorkspace: {} })],
  ];
  it.each(left)("leaves it alone when %s", (_, change) => {
    expect(chosen()).toEqual(["w1"]);
    expect(chosen(change())).toEqual([]);
  });

  it("takes one that finished and was seen, and one this window looks at from elsewhere", () => {
    expect(
      chosen({ ...s1({ waiting: waiting("done") }), claudeSeenDone: { s1: 5 } }),
    ).toEqual(["w1"]);
    expect(chosen(s1({ viewers: [{ id: "local", name: "Me", role: "" }] }))).toEqual(["w1"]);
  });
});

describe("putting them to sleep", () => {
  const said = () => useAppStore.getState().toasts.map((toast) => toast.message);

  it("says how many sleep, once", async () => {
    await sleepIdle();
    expect(vi.mocked(sleepWorkspace).mock.calls.flat().sort()).toEqual(["w1", "w2"]);
    expect(said()).toEqual(["2 sessions sleep. Open one to wake it."]);
  });

  it("asks first what Claude left running, and an unknown answer keeps it awake", async () => {
    vi.mocked(getClaudeOverview).mockImplementation(async (id) => {
      if (id === "s1") return SERVER;
      throw new Error("no");
    });
    await sleepIdle();
    expect(sleepWorkspace).not.toHaveBeenCalled();
    expect(said()).toEqual(["No session went to sleep: all of them are in use."]);
  });

  it("leaves one alone that got work while it asked", async () => {
    vi.mocked(getClaudeOverview).mockImplementation(async () => {
      useAppStore.setState({ chatDrafts: { s1: "wait" } });
      return NOTHING;
    });
    await sleepIdle("r1");
    expect(sleepWorkspace).not.toHaveBeenCalled();
  });

  it("wakes the row again when it fails", async () => {
    vi.mocked(sleepWorkspace).mockRejectedValue(new Error("busy"));
    vi.spyOn(console, "error").mockImplementation(() => {});
    await sleepIdle("r1");
    expect(useAppStore.getState().workspaces[0].sleeping).toBe(false);
    expect(said()[0]).toContain("busy");
  });
});
