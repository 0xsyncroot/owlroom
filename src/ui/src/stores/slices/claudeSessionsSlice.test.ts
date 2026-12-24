import { beforeEach, describe, expect, it } from "vitest";
import type { LiveClaudeSession } from "../../types/claudeSession";
import type { Workspace } from "../../types";
import { useAppStore } from "../useAppStore";
import { selectClaudeSession } from "./claudeSessionsSlice";

function makeLive(overrides: Partial<LiveClaudeSession> = {}): LiveClaudeSession {
  return {
    chat_session_id: "s1",
    workspace_id: "w1",
    pty_id: 7,
    state: "running",
    shared: false,
    cols: 80,
    rows: 24,
    viewers: [],
    typing: [],
    last_send: null,
    waiting: null,
    state_since_ms: 0,
    started_at_ms: 0,
    ...overrides,
  };
}

function makeWorkspace(id: string, remote: string | null): Workspace {
  return {
    id,
    repository_id: "r1",
    name: id,
    branch_name: "main",
    worktree_path: `/tmp/${id}`,
    status: "Active",
    agent_status: "Idle",
    status_line: "",
    created_at: "2026-01-01T00:00:00Z",
    sort_order: 0,
    input_values: null,
    remote_connection_id: remote,
  };
}

const apply = (...args: Parameters<ReturnType<typeof useAppStore.getState>["applyClaudeSessionChanged"]>) =>
  useAppStore.getState().applyClaudeSessionChanged(...args);
const live = (id = "s1") => selectClaudeSession(id)(useAppStore.getState());
const end = (id = "s1") => useAppStore.getState().claudeSessionEnds[id];

describe("claude sessions", () => {
  beforeEach(() => {
    useAppStore.setState({
      workspaces: [makeWorkspace("w1", null), makeWorkspace("w2", "conn-1")],
      sessionsByWorkspace: {},
      claudeSessions: {},
      claudeSessionEnds: {},
      claudeSessionLastExit: {},
    });
  });

  it("keeps no end of a session that was put to sleep, so that opening it goes on", () => {
    apply(makeLive());
    useAppStore.setState({
      workspaces: [{ ...makeWorkspace("w1", null), sleeping: true }],
    });
    useAppStore.getState().endClaudeSession("s1", { kind: "exited", code: -1 });
    expect(end()).toBeUndefined();
    apply(makeLive({ state: "exited" }));
    expect([live(), end()]).toEqual([undefined, undefined]);
  });

  it("keeps the latest state and the machine it runs on", () => {
    apply(makeLive());
    apply(makeLive({ state: "idle" }));
    expect(live()).toMatchObject({ state: "idle", connectionId: null });
    apply({ ...makeLive({ chat_session_id: "s2", workspace_id: "w2" }), remote_connection_id: "conn-1" });
    expect(live("s2")?.connectionId).toBe("conn-1");
    expect(live("s2")).not.toHaveProperty("remote_connection_id");
  });

  it("ignores another machine's session with the same ids", () => {
    apply(makeLive());
    apply({ ...makeLive({ state: "exited" }), remote_connection_id: "conn-9" });
    expect(live()?.state).toBe("running");
  });

  it("ends a session, and a late event does not bring it back", () => {
    apply(makeLive());
    apply(makeLive({ state: "exited" }));
    expect(live()).toBeUndefined();
    expect(end()).toEqual({ kind: "exited", code: null });
    apply(makeLive({ state: "idle" }));
    expect(live()).toBeUndefined();
    apply(makeLive({ pty_id: 8 }));
    expect(live()?.pty_id).toBe(8);
    expect(end()).toBeUndefined();
  });

  it("ignores the exit of a process that was already replaced", () => {
    apply(makeLive({ pty_id: 8 }));
    apply(makeLive({ pty_id: 7, state: "exited" }));
    expect(live()?.pty_id).toBe(8);
  });

  it("keeps the exit code when the exit event follows the output's exit", () => {
    apply(makeLive());
    useAppStore.getState().endClaudeSession("s1", { kind: "exited", code: 1 });
    apply(makeLive({ state: "exited" }));
    expect(end()).toEqual({ kind: "exited", code: 1 });
  });

  it("knows who else stopped Claude, whichever of the two exits comes first", () => {
    const thuy = { id: "c-1", name: "Mai", role: "BA" };
    const byThuy = { kind: "exited", code: null, stoppedBy: thuy };
    apply(makeLive());
    useAppStore.getState().endClaudeSession("s1", { kind: "exited", code: 129 });
    apply(makeLive({ state: "exited", stopped_by: thuy }));
    expect(end()).toEqual(byThuy);

    apply(makeLive({ pty_id: 8 }));
    apply(makeLive({ pty_id: 8, state: "exited", stopped_by: thuy }));
    useAppStore.getState().endClaudeSession("s1", { kind: "exited", code: 129 });
    expect(end()).toEqual(byThuy);
  });

  it("doesn't tell a person about their own stop", () => {
    apply(makeLive());
    apply(makeLive({ state: "exited", stopped_by: { id: "local", name: "Minh", role: "" } }));
    expect(end()).toEqual({ kind: "exited", code: null });
  });

  it("shows a session the host stopped sharing as closed, and opens it when shared again", () => {
    const remote = { chat_session_id: "s2", workspace_id: "w2", remote_connection_id: "conn-1" };
    apply({ ...makeLive({ shared: true }), ...remote });
    apply({ ...remote, shared: false });
    expect(live("s2")).toBeUndefined();
    expect(end("s2")).toEqual({ kind: "unshared" });
    apply({ ...makeLive({ shared: true }), ...remote });
    expect(end("s2")).toBeUndefined();
  });

  it("takes one machine's list without touching the others", () => {
    apply(makeLive());
    apply({ ...makeLive({ chat_session_id: "s2", workspace_id: "w2" }), remote_connection_id: "conn-1" });
    useAppStore
      .getState()
      .replaceClaudeSessions("conn-1", [makeLive({ chat_session_id: "s3", workspace_id: "w2" })]);
    expect(Object.keys(useAppStore.getState().claudeSessions).sort()).toEqual(["s1", "s3"]);
  });

  it("drops a machine's sessions when it disconnects", () => {
    apply(makeLive());
    apply({ ...makeLive({ chat_session_id: "s2", workspace_id: "w2" }), remote_connection_id: "conn-1" });
    useAppStore.getState().clearRemoteData("conn-1");
    expect(Object.keys(useAppStore.getState().claudeSessions)).toEqual(["s1"]);
  });

  it("does not close a local session when sharing changes while nothing runs", () => {
    apply({ chat_session_id: "s1", workspace_id: "w1", shared: true });
    apply({ chat_session_id: "s1", workspace_id: "w1", shared: false });
    expect(end()).toBeUndefined();
  });

  it("lets a session open again when the host shares it before Claude runs", () => {
    const remote = { chat_session_id: "s2", workspace_id: "w2", remote_connection_id: "conn-1" };
    apply({ ...remote, shared: false });
    expect(end("s2")).toEqual({ kind: "unshared" });
    apply({ ...remote, shared: true });
    expect(end("s2")).toBeUndefined();
  });
});
