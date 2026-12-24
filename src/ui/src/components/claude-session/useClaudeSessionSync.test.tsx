// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession, Workspace } from "../../types";
import type { ClaudeSessionEntry } from "../../types/claudeSession";
import { makeEntry } from "./testing";
import { useClaudeSessionSync } from "./useClaudeSessionSync";

const host = vi.hoisted(() => ({
  list: vi.fn(),
  chats: vi.fn(),
  emit: {} as Record<string, (event: { payload: unknown }) => void>,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (event: { payload: unknown }) => void) => {
    host.emit[name] = handler;
    return Promise.resolve(() => {});
  },
}));
vi.mock("../../services/tauri/chatSessions", () => ({ listChatSessions: host.chats }));
vi.mock("../../services/tauri/claudeSession", () => ({
  listClaudeSessions: host.list,
  getCoworkIdentity: () => Promise.resolve(null),
}));

function Harness() {
  useClaudeSessionSync();
  return null;
}
const stored = { id: "s1", workspace_id: "w1", agent_status: "Idle" } as ChatSession;
const chat = () => useAppStore.getState().sessionsByWorkspace.w1?.[0];
const change = (over: Partial<ClaudeSessionEntry>) =>
  act(async () => useAppStore.getState().applyClaudeSessionChanged(makeEntry(over)));

describe("useClaudeSessionSync", () => {
  let root: Root;
  const mount = async () => {
    root = createRoot(document.createElement("div"));
    await act(async () => root.render(<Harness />));
  };

  beforeEach(() => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    host.list.mockReset().mockResolvedValue([]);
    useAppStore.setState({
      workspaces: [{ id: "w1", remote_connection_id: null } as Workspace],
      sessionsByWorkspace: { w1: [stored] },
      claudeSessions: {},
      claudeSessionEnds: {},
      claudeSessionLastExit: {},
      activeRemoteIds: [],
      selectedWorkspaceId: "w1",
      selectedSessionIdByWorkspaceId: {},
      sessionsLoadedByWorkspace: { w1: true },
      toasts: [],
    });
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  });

  it("shows on the tab what Claude does and that it needs someone", async () => {
    await mount();
    await change({ state: "running" });
    expect(chat()).toMatchObject({ agent_status: "Running", needs_attention: false });
    await change({ waiting: { reason: "question", detail: "Which one?", since_ms: 0 } });
    expect(chat()).toMatchObject({ needs_attention: true, attention_kind: "Ask" });
    await change({ state: "exited" });
    expect(chat()).toMatchObject({ agent_status: "Idle", needs_attention: false });
  });

  it("keeps the terminal's state when the list of chats loads after it", async () => {
    host.list.mockResolvedValue([makeEntry({ state: "running" })]);
    useAppStore.setState({ sessionsByWorkspace: {} });
    await mount();
    await act(async () => useAppStore.setState({ sessionsByWorkspace: { w1: [stored] } }));
    expect(chat()?.agent_status).toBe("Running");
  });

  it("asks a machine for its sessions once it connects", async () => {
    await mount();
    await act(async () => useAppStore.setState({ activeRemoteIds: ["conn"] }));
    expect(host.list.mock.calls).toEqual([[null], ["conn"]]);
  });

  describe("a session of another machine, with its workspace open here", () => {
    const row = (id: string, name = id) =>
      ({ id, name, workspace_id: "w1", status: "Active", agent_status: "Idle" }) as ChatSession;
    const { connectionId: _, ...live } = makeEntry({ shared: true });
    const tell = (payload: object) =>
      act(async () =>
        host.emit["claude-session-changed"]({
          payload: { ...payload, remote_connection_id: "conn" },
        }),
      );
    const unshared = { chat_session_id: "s1", workspace_id: "w1", shared: false };
    const tabs = () => useAppStore.getState().sessionsByWorkspace.w1.map((c) => c.id);
    const selected = () => useAppStore.getState().selectedSessionIdByWorkspaceId.w1;

    beforeEach(() => {
      host.chats.mockReset().mockResolvedValue([row("s1", "Fix the form"), row("s2")]);
      useAppStore.setState({
        workspaces: [{ id: "w1", remote_connection_id: "conn" } as Workspace],
        sessionsByWorkspace: { w1: [] },
      });
    });

    it("opens it as soon as it is shared, when no tab is there", async () => {
      host.chats.mockResolvedValue([row("s1")]);
      await mount();
      await tell({ ...live, waiting: { reason: "question", detail: null, since_ms: 0 } });
      expect(tabs()).toEqual(["s1"]);
      expect(selected()).toBe("s1");
      expect(chat()).toMatchObject({ needs_attention: true, attention_kind: "Ask" });
    });

    it("only adds the tab when the person is in another", async () => {
      useAppStore.setState({
        sessionsByWorkspace: { w1: [row("s2")] },
        selectedSessionIdByWorkspaceId: { w1: "s2" },
      });
      await mount();
      await tell(live);
      expect(tabs()).toEqual(["s2", "s1"]);
      expect(selected()).toBe("s2");
    });

    it("finds it when the list of chats was asked for before it was shared", async () => {
      useAppStore.setState({ sessionsByWorkspace: {}, sessionsLoadedByWorkspace: {} });
      await mount();
      await tell(live);
      expect(host.chats).not.toHaveBeenCalled();
      await act(async () => useAppStore.getState().setSessionsForWorkspace("w1", []));
      expect(tabs()).toEqual(["s1"]);
    });

    it("asks once for a session the machine doesn't list, and again after a failure", async () => {
      host.chats.mockRejectedValueOnce(new Error("gone")).mockResolvedValue([]);
      vi.spyOn(console, "error").mockImplementationOnce(() => {});
      await mount();
      await tell(live);
      await tell({ ...live, state: "running" });
      await tell({ ...live, state: "idle" });
      expect(host.chats).toHaveBeenCalledTimes(2);
    });

    it("takes the tab away with one line when sharing ends", async () => {
      useAppStore.setState({
        sessionsByWorkspace: { w1: [row("s1", "Fix the form"), row("s2")] },
        selectedSessionIdByWorkspaceId: { w1: "s1" },
      });
      await mount();
      await tell(live);
      await tell(unshared);
      expect(tabs()).toEqual(["s2"]);
      expect(selected()).toBe("s2");
      expect(useAppStore.getState().toasts.map((toast) => toast.message)).toEqual([
        "Remote is off for Fix the form now.",
      ]);
      await tell(live);
      expect(tabs()).toEqual(["s2", "s1"]);
    });

    it("leaves an empty workspace when the only one ends", async () => {
      useAppStore.setState({ sessionsByWorkspace: { w1: [row("s1")] } });
      await mount();
      await tell(unshared);
      expect(tabs()).toEqual([]);
      expect(selected()).toBeUndefined();
    });
  });
});
