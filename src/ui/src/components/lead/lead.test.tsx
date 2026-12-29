// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import type { CreateWorkspaceOptions } from "../../hooks/useCreateWorkspace";
import { useAppStore } from "../../stores/useAppStore";
import type { Repository, Workspace } from "../../types";
import type { ChatSession } from "../../types/chat";
import type { TeamMember } from "../../types/claudeTeam";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { LeadLink } from "./LeadLink";
import { LeadPeople } from "./LeadPeople";
import { askPerson, isAsked } from "./leadTemplate";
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

describe("askPerson", () => {
  const mai = { name: "Mai", role: "business\nrules" };
  const maiAnh = { name: "Mai Anh", role: "" };
  const HOW = "How to work, when this is more than one small task:\n1. Look";
  const ASK =
    "Who to ask. When a question is theirs, tag them and wait for the answer. Tell the sessions to do so too:";

  it("puts people between the request and how to work, and takes them out again", () => {
    const before = `Fix the login\n\n${HOW}`;
    const one = askPerson(before, mai, true);
    expect(one).toBe(`Fix the login\n\n${ASK}\n- Mai: business rules\n\n${HOW}`);
    const two = askPerson(one, maiAnh, true);
    expect(two).toBe(`Fix the login\n\n${ASK}\n- Mai: business rules\n- Mai Anh\n\n${HOW}`);
    expect([isAsked(two, mai), isAsked(two, maiAnh)]).toEqual([true, true]);
    expect(askPerson(two, mai, true)).toBe(two);
    const other = askPerson(two, mai, false);
    expect([isAsked(other, mai), isAsked(other, maiAnh)]).toEqual([false, true]);
    expect(askPerson(other, maiAnh, false)).toBe(before);
  });

  it("works when the rest of the message is gone, and leaves the person's own words alone", () => {
    const own = "- Mai: look at this\nFix the login";
    expect(isAsked(own, mai)).toBe(false);
    expect(askPerson(own, mai, false)).toBe(own);
    const asked = askPerson(own, mai, true);
    expect(asked).toBe(`${own}\n\n${ASK}\n- Mai: business rules`);
    expect(askPerson(asked, mai, false)).toBe(own);
    expect(askPerson("", mai, true)).toBe(`${ASK}\n- Mai: business rules`);
    // What was written behind the name goes with the line, nothing else does.
    expect(askPerson(`${ASK}\n- Mai: rates, be brief\n\nThanks`, mai, false)).toBe("Thanks");
  });
});

describe("LeadPeople", () => {
  const member = (name: string, over: Partial<TeamMember> = {}): TeamMember => ({
    id: name, name, role: "", color: 1, is_host: false, is_you: false, sessions: [], ...over,
  });
  const you = member("Hiep", { is_you: true, is_host: true });
  let text: string;
  const show = async (team: TeamMember[]) => {
    const ref = { current: null };
    const draw = () => (
      <LeadPeople workspaceId="w1" team={team} text={text} setText={(next) => (text = next)} textareaRef={ref} />
    );
    const { container, rerender } = await renderUi(draw());
    const chip = (name: string) =>
      [...container.querySelectorAll<HTMLButtonElement>("[aria-pressed]")].find((b) => b.textContent?.includes(name))!;
    const click = async (button: HTMLButtonElement) => {
      await actUi(() => button.click());
      await rerender(draw());
    };
    return { container, chip, click };
  };
  beforeEach(() => {
    text = "Fix the login";
    useAppStore.setState({ remoteScopes: { workspaces: [], projects: [] }, localServerRunning: true });
  });

  it("asks for nothing when nobody else is there", async () => {
    const { container } = await show([you]);
    expect(container.textContent).toBe("Nobody else is connected now. You can tag people later with @ in a message.");
    expect(container.querySelector("button")).toBeNull();
  });

  it("writes who is chosen into the message, and says when they can't see it", async () => {
    const { container, chip, click } = await show([you, member("Mai", { role: "BA" }), member("Lan")]);
    expect(container.querySelectorAll("[aria-pressed]")).toHaveLength(2);
    expect(container.textContent).not.toContain("They can’t answer");
    await click(chip("Mai"));
    expect(text).toContain("tag them and wait for the answer");
    expect(text).toMatch(/\n- Mai: BA$/);
    expect(chip("Mai").getAttribute("aria-pressed")).toBe("true");
    expect(container.textContent).toContain("They can’t answer until they see all sessions here.");
    await actUi(() => useAppStore.setState({ remoteScopes: { workspaces: ["w1"], projects: [] } }));
    expect(container.textContent).not.toContain("They can’t answer");
    await click(chip("Mai"));
    expect(text).toBe("Fix the login");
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
