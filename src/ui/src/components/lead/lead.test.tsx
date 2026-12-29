// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import type { CreateWorkspaceOptions } from "../../hooks/useCreateWorkspace";
import { useAppStore } from "../../stores/useAppStore";
import type { Repository, Workspace } from "../../types";
import type { ChatSession } from "../../types/chat";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { LeadLink } from "./LeadLink";
import { startLead } from "./startLead";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
  create: vi.fn<(repoId: string, options: CreateWorkspaceOptions) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("../../hooks/useCreateWorkspace", () => ({ createWorkspaceOrchestrated: host.create }));

const chat = (id: string, over: Partial<ChatSession> = {}) =>
  ({ id, workspace_id: "w1", name: id, name_edited: true, status: "Active", ...over }) as ChatSession;
const place = (over: Partial<Workspace> = {}) =>
  ({ id: "w1", repository_id: "r1", name: "w1", status: "Active", remote_connection_id: null, ...over }) as Workspace;

let answers: Record<string, unknown>;
const calls = (command: string) =>
  host.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
/** A new row of the project, with the empty session every new row has. */
const newRow = (before: () => void = () => {}) =>
  host.create.mockImplementation(async (_repo, { beforeOpen }) => {
    before();
    const sessionId = await beforeOpen?.({ workspaceId: "w2", sessionId: "empty" });
    return { workspaceId: "w2", sessionId };
  });

beforeEach(() => {
  answers = {};
  host.create.mockReset();
  host.invoke.mockReset().mockImplementation(async (command, args) => {
    const answer = answers[command];
    if (answer instanceof Error) throw answer;
    if (command === "create_chat_session") {
      return chat("lead", { workspace_id: String(args?.workspaceId), is_lead: true, name: "Lead" });
    }
    return answer ?? null;
  });
  useAppStore.setState({
    repositories: [{ id: "r1", name: "Shop" } as Repository],
    workspaces: [place(), place({ id: "w2" })],
    sessionsByWorkspace: { w1: [chat("s1")] },
    selectedWorkspaceId: null,
    selectedSessionIdByWorkspaceId: {},
    selectedModelProvider: {},
    pendingChatPrompts: [],
    chatDrafts: {},
    claudePlaces: {},
    activeModal: null,
    toasts: [],
  });
});
afterEach(cleanupUi);

describe("startLead", () => {
  it("opens in a project at once, in place of the empty session, and sends nothing", async () => {
    newRow();
    await startLead({ repoId: "r1" });
    expect(host.create.mock.calls[0][0]).toBe("r1");
    expect(calls("create_chat_session")).toEqual([{ workspaceId: "w2", lead: true }]);
    expect(calls("archive_chat_session")).toEqual([{ sessionId: "empty", autoReplace: false }]);
    expect(await host.create.mock.results[0].value).toEqual({ workspaceId: "w2", sessionId: "lead" });
    const s = useAppStore.getState();
    expect(s.activeModal).toBeNull();
    // The person sends the first message.
    expect(s.pendingChatPrompts).toEqual([]);
    expect(s.selectedModelProvider.lead).toBe("anthropic");
    expect(calls("set_app_setting")).toEqual([{ key: "model_provider:lead", value: "anthropic" }]);
  });

  it("has the first message ready, with the place for the request marked", async () => {
    newRow(() => expect(useAppStore.getState().chatDrafts).toEqual({}));
    await startLead({ repoId: "r1" });
    await startLead({ workspaceId: "w1" });
    const s = useAppStore.getState();
    expect(Object.keys(s.chatDrafts)).toEqual(["lead"]);
    const text = s.chatDrafts.lead;
    // Typing replaces what is marked: the first line, and nothing of the rest.
    const [from, to] = s.claudePlaces.lead.selection;
    expect(text.slice(from, to)).toBe("[Write what you want done here]");
    expect(text.slice(0, from) + "Fix the login" + text.slice(to)).toMatch(/^Fix the login\n\nHow to work, .+:\n1\. /);
  });

  it("shows the lead when the list was loaded with the empty session first", async () => {
    // The new row asks for its sessions as soon as it is there.
    newRow(() => useAppStore.getState().setSessionsForWorkspace("w2", [chat("empty", { workspace_id: "w2" })]));
    await startLead({ repoId: "r1" });
    const s = useAppStore.getState();
    expect(s.sessionsByWorkspace.w2.map((session) => session.id)).toEqual(["lead"]);
    expect(s.selectedSessionIdByWorkspaceId.w2).toBe("lead");
  });

  it("joins a session that has a copy of the code of its own", async () => {
    await startLead({ workspaceId: "w1" });
    expect(host.create).not.toHaveBeenCalled();
    expect(calls("create_chat_session")).toEqual([{ workspaceId: "w1", lead: true }]);
    const s = useAppStore.getState();
    expect(s.sessionsByWorkspace.w1.map((session) => session.id)).toEqual(["s1", "lead"]);
    expect(s.selectedSessionIdByWorkspaceId.w1).toBe("lead");
  });

  it("gets a row of its own beside a session in the project's folder", async () => {
    useAppStore.setState({ workspaces: [place({ in_project: true }), place({ id: "w2", in_project: true })] });
    newRow();
    await startLead({ workspaceId: "w1" });
    expect(host.create.mock.calls[0][0]).toBe("r1");
    expect(useAppStore.getState().sessionsByWorkspace.w1.map((session) => session.id)).toEqual(["s1"]);
  });

  it("says why there is none, and the next click tries again", async () => {
    answers.create_chat_session = new Error("database is locked");
    await startLead({ workspaceId: "w1" });
    host.create.mockRejectedValueOnce(new Error("no space left"));
    await startLead({ repoId: "r1" });
    const told = useAppStore.getState().toasts.map((toast) => toast.message);
    expect(told).toEqual([
      "The session did not start: database is locked",
      "The session did not start: no space left",
    ]);
    delete answers.create_chat_session;
    await startLead({ workspaceId: "w1" });
    expect(useAppStore.getState().selectedSessionIdByWorkspaceId.w1).toBe("lead");
  });

  it("makes one for two clicks", async () => {
    await Promise.all([startLead({ workspaceId: "w1" }), startLead({ workspaceId: "w1" })]);
    expect(calls("create_chat_session")).toHaveLength(1);
  });
});

describe("LeadLink", () => {
  it("leads back to the session that opened this one", async () => {
    useAppStore.setState({
      sessionsByWorkspace: {
        w1: [chat("lead", { is_lead: true, name: "Lead" }), chat("a", { parent_session_id: "lead" })],
      },
    });
    const { container, rerender } = await renderUi(<LeadLink workspaceId="w1" sessionId="lead" />);
    expect(container.innerHTML).toBe("");
    await rerender(<LeadLink workspaceId="w1" sessionId="a" />);
    expect(container.textContent).toBe("Lead");
    await actUi(() => container.querySelector("button")?.click());
    expect(useAppStore.getState().selectedSessionIdByWorkspaceId.w1).toBe("lead");
  });
});
