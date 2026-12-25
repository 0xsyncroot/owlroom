// @vitest-environment happy-dom

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatSession } from "../../types/chat";

const mocks = vi.hoisted(() => ({
  listChatSessions: vi.fn(),
  createChatSession: vi.fn(),
  archiveChatSession: vi.fn(),
  renameChatSession: vi.fn(),
  ask: vi.fn(),
  applySelectedModel: vi.fn(),
  setClaudeSessionShared: vi.fn(),
  stopClaudeSession: vi.fn(),
  message: vi.fn(),
  createProjectSession: vi.fn(),
}));
vi.mock("../sidebar/workspaceActions", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../sidebar/workspaceActions")>()),
  createProjectSession: mocks.createProjectSession,
}));
vi.mock("../../services/tauri/claudeSession", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauri/claudeSession")>()),
  setClaudeSessionShared: mocks.setClaudeSessionShared,
  stopClaudeSession: mocks.stopClaudeSession,
}));
vi.mock("../../services/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauri")>()),
  listChatSessions: mocks.listChatSessions,
  createChatSession: mocks.createChatSession,
  archiveChatSession: mocks.archiveChatSession,
  renameChatSession: mocks.renameChatSession,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: mocks.ask, message: mocks.message }));
vi.mock("../chat/applySelectedModel", () => ({ applySelectedModel: mocks.applySelectedModel }));

import { useAppStore } from "../../stores/useAppStore";
import { makeEntry } from "../claude-session/testing";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { closeSessions, createNestedSession, loadSessions, openSession, renameSession, setSessionRemote, stopSession } from "./sessionActions";

const WS = "w";

function session(id: string, over: Partial<ChatSession> = {}): ChatSession {
  return {
    id,
    workspace_id: WS,
    session_id: null,
    name: `Chat ${id}`,
    name_edited: false,
    turn_count: 3,
    sort_order: 0,
    status: "Active",
    created_at: "2026-05-01T00:00:00Z",
    archived_at: null,
    cli_invocation: null,
    agent_status: "Stopped",
    needs_attention: false,
    attention_kind: null,
    ...over,
  };
}

const a = session("a");
const b = session("b");
const store = () => useAppStore.getState();
const ids = () => store().sessionsByWorkspace[WS].map((s) => s.id);

beforeEach(() => {
  vi.clearAllMocks();
  vi.spyOn(console, "error").mockImplementation(() => {});
  mocks.archiveChatSession.mockResolvedValue(null);
  mocks.applySelectedModel.mockResolvedValue(undefined);
  useAppStore.setState({
    workspaces: [],
    selectedWorkspaceId: WS,
    sessionsByWorkspace: { [WS]: [a, b] },
    selectedSessionIdByWorkspaceId: { [WS]: "a" },
    sessionFolds: {},
    diffTabsByWorkspace: {},
    fileTabsByWorkspace: {},
    chatDrafts: {},
    pendingAttachmentsBySession: {},
    composerDocRefs: {},
    toasts: [],
  });
});

describe("closing sessions", () => {
  it("closes one that isn't on the screen without a question", async () => {
    await closeSessions(WS, [b]);
    expect(mocks.ask).not.toHaveBeenCalled();
    expect(mocks.archiveChatSession).toHaveBeenCalledWith("b", true);
    expect(ids()).toEqual(["a"]);
    expect(store().selectedSessionIdByWorkspaceId[WS]).toBe("a");
  });

  it("asks before it closes the one on the screen, and respects cancel", async () => {
    mocks.ask.mockResolvedValue(false);
    await closeSessions(WS, [a]);
    expect(mocks.ask).toHaveBeenCalledOnce();
    expect(mocks.ask.mock.calls[0][0]).toContain("Chat a");
    expect(mocks.archiveChatSession).not.toHaveBeenCalled();
  });

  it("asks once for several running ones", async () => {
    mocks.ask.mockResolvedValue(true);
    const running = [session("a", { agent_status: "Running" }), session("b", { agent_status: "Running" })];
    useAppStore.setState({ sessionsByWorkspace: { [WS]: [...running, session("c")] } });
    await closeSessions(WS, running);
    expect(mocks.ask).toHaveBeenCalledOnce();
    expect(ids()).toEqual(["c"]);
  });

  it("tells a failure and keeps the row", async () => {
    mocks.archiveChatSession.mockRejectedValue("busy");
    await closeSessions(WS, [b]);
    expect(ids()).toEqual(["a", "b"]);
    expect(store().toasts).toHaveLength(1);
  });
});

describe("a new session on the same files", () => {
  it("opens it and unfolds the row it hangs under", async () => {
    mocks.createChatSession.mockResolvedValue(session("c"));
    store().setSessionFold(WS, true);
    await createNestedSession(WS);
    expect(mocks.createChatSession).toHaveBeenCalledWith(WS);
    expect(mocks.applySelectedModel).not.toHaveBeenCalled();
    expect(store().selectedSessionIdByWorkspaceId[WS]).toBe("c");
    expect(store().sessionFolds[WS]).not.toBe(true);
  });

  it("starts it on another agent's model, and still opens when that fails", async () => {
    mocks.createChatSession.mockResolvedValue(session("c"));
    mocks.applySelectedModel.mockRejectedValue(new Error("offline"));
    await createNestedSession(WS, { model: "gpt-5-codex", provider: "codex" });
    expect(mocks.applySelectedModel).toHaveBeenCalledWith("c", "gpt-5-codex", "codex");
    expect(store().selectedSessionIdByWorkspaceId[WS]).toBe("c");
  });

  it("opens another one of the project next to one in the project's folder", async () => {
    const row = makeWorkspace(WS, { repository_id: "r1", in_project: true });
    store().setSessionsForWorkspace(WS, [a]);
    useAppStore.setState({ workspaces: [row] });
    await createNestedSession(WS);
    expect(mocks.createProjectSession).toHaveBeenCalledWith("r1", null);
    expect(mocks.createChatSession).not.toHaveBeenCalled();

    // It joins the row that lost its last session, a copy of its own, and
    // what is on another machine.
    mocks.createChatSession.mockResolvedValue(session("c"));
    store().setSessionsForWorkspace(WS, []);
    await createNestedSession(WS);
    store().setSessionsForWorkspace(WS, [a]);
    useAppStore.setState({ workspaces: [{ ...row, in_project: false }] });
    await createNestedSession(WS);
    useAppStore.setState({ workspaces: [{ ...row, remote_connection_id: "far" }] });
    await createNestedSession(WS);
    expect(mocks.createChatSession).toHaveBeenCalledTimes(3);
    expect(mocks.createProjectSession).toHaveBeenCalledOnce();
  });

  it("makes one for two quick clicks", async () => {
    let done = (_: ChatSession) => {};
    mocks.createChatSession.mockImplementation(() => new Promise((resolve) => (done = resolve)));
    const both = [createNestedSession(WS), createNestedSession(WS)];
    done(session("c"));
    await Promise.all(both);
    expect(mocks.createChatSession).toHaveBeenCalledOnce();
  });
});

describe("loading and naming", () => {
  it("asks once for two callers, and again when the list changed meanwhile", async () => {
    mocks.listChatSessions
      .mockImplementationOnce(async () => {
        store().addChatSession(session("c"));
        return [a, b];
      })
      .mockResolvedValue([a, b, session("c")]);
    await Promise.all([loadSessions(WS), loadSessions(WS)]);
    expect(mocks.listChatSessions).toHaveBeenCalledTimes(2);
    expect(ids()).toEqual(["a", "b", "c"]);
  });

  it("keeps a folded group folded when its main session opens", () => {
    store().setSessionFold(WS, true);
    openSession(WS, "a");
    expect(store().sessionFolds[WS]).toBe(true);
    openSession(WS, "b");
    expect(store().sessionFolds[WS]).not.toBe(true);
  });

  it("renames to the trimmed name, and does nothing for the same or no name", async () => {
    mocks.renameChatSession.mockResolvedValue(undefined);
    await renameSession(a, "  ");
    await renameSession(a, "Chat a ");
    expect(mocks.renameChatSession).not.toHaveBeenCalled();
    await renameSession(a, " Cart ");
    expect(mocks.renameChatSession).toHaveBeenCalledWith("a", "Cart");
    expect(store().sessionsByWorkspace[WS][0]).toMatchObject({ name: "Cart", name_edited: true });
  });
});

describe("setSessionRemote from a menu", () => {
  const toasts = () => store().toasts.map((toast) => toast.message);
  it("says that people can read the whole conversation", async () => {
    useAppStore.setState({ toasts: [] });
    mocks.setClaudeSessionShared.mockResolvedValue(null);
    await setSessionRemote("a", true, true);
    expect(toasts()).toEqual([expect.stringMatching(/^Remote is on\. .*read the whole conversation/)]);
    await setSessionRemote("a", false, true);
    expect(toasts()).toHaveLength(1);
  });
  it("says only that it failed when it did", async () => {
    useAppStore.setState({ toasts: [] });
    mocks.setClaudeSessionShared.mockRejectedValue("offline");
    await setSessionRemote("a", true, true);
    expect(toasts().join()).not.toContain("Remote is on");
  });
});

describe("stopSession", () => {
  const running = (...sessionIds: string[]) =>
    useAppStore.setState({
      claudeSessions: Object.fromEntries(
        sessionIds.map((id) => [id, makeEntry({ chat_session_id: id, workspace_id: WS })]),
      ),
      claudeStopsAsked: {},
    });
  beforeEach(() => {
    mocks.stopClaudeSession.mockResolvedValue(undefined);
    useAppStore.setState({
      sessionsByWorkspace: {
        [WS]: [
          session("grandchild", { parent_session_id: "child" }),
          session("lead", { is_lead: true }),
          session("child", { parent_session_id: "lead" }),
          session("ended", { parent_session_id: "lead" }),
          b,
        ],
      },
    });
  });

  it("asks whether the sessions it opened stop too, those further down included", async () => {
    running("lead", "child", "grandchild", "b");
    mocks.message.mockResolvedValue("Stop all");
    await stopSession("lead");
    expect(mocks.message.mock.lastCall?.[0]).toContain("2 sessions that are still running");
    expect(mocks.stopClaudeSession).toHaveBeenCalledWith("lead", true);
    expect(store().claudeStopsAsked).toEqual({ lead: true, child: true, grandchild: true });
  });

  it("stops only the lead, or nothing", async () => {
    running("lead", "child");
    mocks.message.mockResolvedValueOnce("Only this one").mockResolvedValueOnce("Cancel");
    await stopSession("lead");
    await stopSession("lead");
    expect(mocks.stopClaudeSession.mock.calls).toEqual([["lead"]]);
  });

  it("doesn't ask when nothing it opened runs", async () => {
    running("lead", "b");
    await stopSession("lead");
    expect(mocks.message).not.toHaveBeenCalled();
    expect(mocks.ask).not.toHaveBeenCalled();
    expect(mocks.stopClaudeSession).toHaveBeenCalledWith("lead");
  });
});
