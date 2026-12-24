// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { NEW_LEAD_DRAFT } from "../../stores/slices/claudeTeamSlice";
import { useAppStore } from "../../stores/useAppStore";
import type { Repository, Workspace } from "../../types";
import type { ChatSession } from "../../types/chat";
import type { TeamMember } from "../../types/claudeTeam";
import type { CreateWorkspaceOptions } from "../../hooks/useCreateWorkspace";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { LeadLink } from "./LeadLink";
import { leadPrompt } from "./leadPrompt";
import { StartLeadModal } from "./StartLeadModal";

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

const member = (over: Partial<TeamMember>): TeamMember => ({
  id: "v1",
  name: "Mai",
  role: "BA",
  color: 2,
  is_host: false,
  is_you: false,
  sessions: [],
  ...over,
});
const team = [
  member({ id: "local", name: "Hung", is_host: true, is_you: true }),
  member({ id: "v1" }),
  member({ id: "v2", name: "Hieu", role: "" }),
];
const chat = (id: string, over: Partial<ChatSession> = {}) =>
  ({ id, workspace_id: "w1", name: id, name_edited: true, status: "Active", ...over }) as ChatSession;

let answers: Record<string, unknown>;
const calls = (command: string) =>
  host.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
const button = (name: string) =>
  [...document.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === name);
const type = (field: Element | null | undefined, value: string) =>
  actUi(() => {
    const proto = field instanceof HTMLTextAreaElement ? HTMLTextAreaElement : HTMLInputElement;
    Object.getOwnPropertyDescriptor(proto.prototype, "value")?.set?.call(field, value);
    field?.dispatchEvent(new Event("input", { bubbles: true }));
  });
const open = async (data: Record<string, unknown>) => {
  useAppStore.getState().openModal("startLead", data);
  await renderUi(<StartLeadModal />);
};

beforeEach(() => {
  answers = { list_team: team, create_chat_session: chat("lead", { is_lead: true, name: "Lead" }) };
  host.create.mockReset();
  host.invoke.mockReset().mockImplementation(async (command) => {
    const answer = answers[command];
    if (answer instanceof Error) throw answer;
    return answer ?? null;
  });
  useAppStore.setState({
    repositories: [{ id: "r1", name: "Shop" } as Repository],
    workspaces: [
      { id: "w1", repository_id: "r1", name: "w1", status: "Active", remote_connection_id: null } as Workspace,
    ],
    sessionsByWorkspace: { w1: [chat("s1")] },
    selectedWorkspaceId: null,
    selectedSessionIdByWorkspaceId: {},
    claudeTeams: {},
    pendingChatPrompts: [],
    leadDraft: NEW_LEAD_DRAFT,
    remoteScopes: { workspaces: [], projects: [] },
    localServerRunning: true,
    toasts: [],
  });
});
afterEach(async () => {
  await cleanupUi();
  // The team is followed a moment longer, for the next part of the screen.
  await new Promise((done) => setTimeout(done, 5));
});

describe("leadPrompt", () => {
  it("has who to ask and the work as typed, and nothing else", () => {
    expect(
      leadPrompt("Who to ask", [{ name: "Mai", about: "business\nquestions" }, { name: "Hieu", about: " " }], "1. A\n2. B\n"),
    ).toBe("Who to ask\n@Mai: business questions\n@Hieu\n\n1. A\n2. B");
    expect(leadPrompt("Who to ask", [], " Do it ")).toBe("Do it");
    expect(leadPrompt("Who to ask", [], "")).toBe("");
  });
});

describe("StartLeadModal", () => {
  it("starts a lead on the same files with the message that was shown", async () => {
    await open({ workspaceId: "w1" });
    const boxes = [...document.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    // Not this person.
    expect(boxes.map((b) => b.closest("label")?.textContent)).toEqual(["HHieu", "MMai - BA"]);
    await actUi(() => boxes[1].click());
    const about = document.querySelector('[aria-label="What Mai is responsible for"]');
    expect((about as HTMLInputElement).value).toBe("BA");
    await type(about, "business questions");
    await type(document.querySelector("textarea"), "1. Rates");
    const text = "Who to ask\n@Mai: business questions\n\n1. Rates";
    expect(document.querySelector('[role="region"]')?.textContent).toBe(text);

    await actUi(() => button("Start")?.click());
    expect(calls("create_chat_session")).toEqual([{ workspaceId: "w1", lead: true }]);
    // Somebody takes part, so they can see it.
    expect(calls("set_workspace_shared")).toEqual([{ workspaceId: "w1", shared: true }]);
    const s = useAppStore.getState();
    expect(s.pendingChatPrompts.map(({ sessionId, prompt }) => [sessionId, prompt])).toEqual([["lead", text]]);
    expect(s.selectedSessionIdByWorkspaceId.w1).toBe("lead");
    expect(s.selectedModelProvider.lead).toBe("anthropic");
    expect(s.activeModal).toBeNull();
    expect(s.leadDraft).toEqual(NEW_LEAD_DRAFT);
  });

  it("finds one of many people, and keeps who was chosen", async () => {
    answers.list_team = Array.from({ length: 50 }, (_, i) => ({
      ...team[0],
      id: `v${i}`,
      name: `Person ${i}`,
      role: i === 7 ? "Kế toán" : "",
      is_you: false,
    }));
    await open({ workspaceId: "w1" });
    const boxes = () => [...document.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    expect(boxes()).toHaveLength(50);
    await actUi(() => boxes()[0].click());
    const search = document.querySelector('[aria-label="Find a person"]');
    await type(search, "ke toan");
    expect(boxes().map((box) => box.closest("label")?.textContent)).toEqual(["P7Person 7 - Kế toán"]);
    await actUi(() => boxes()[0].click());
    expect(document.querySelector('[role="region"]')?.textContent).toContain("@Person 7: Kế toán");
    await type(search, "");
    expect(boxes().filter((box) => box.checked)).toHaveLength(2);
  });

  it("shares nothing when nobody takes part, or when that was switched off", async () => {
    await open({ workspaceId: "w1" });
    const remote = document.querySelector<HTMLElement>('[role="switch"]');
    expect(remote?.getAttribute("aria-checked")).toBe("false");
    await actUi(() => document.querySelectorAll<HTMLElement>('input[type="checkbox"]')[0].click());
    expect(remote?.getAttribute("aria-checked")).toBe("true");
    await actUi(() => remote?.click());
    expect(document.body.textContent).toContain("can’t see this session until Remote is on");
    await actUi(() => button("Start")?.click());
    expect(calls("create_chat_session")).toHaveLength(1);
    expect(calls("set_workspace_shared")).toEqual([]);
  });

  it("keeps everything when it failed, so that Start tries again", async () => {
    answers.create_chat_session = new Error("database is locked");
    await open({ workspaceId: "w1" });
    await type(document.querySelector("textarea"), "1. Rates");
    await actUi(() => button("Start")?.click());
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("database is locked");
    expect(document.querySelector("textarea")?.value).toBe("1. Rates");
    answers.create_chat_session = chat("lead", { is_lead: true });
    await actUi(() => button("Start")?.click());
    expect(useAppStore.getState().pendingChatPrompts[0]?.prompt).toBe("1. Rates");
  });

  it("starts in a new copy of a project, in place of its empty session", async () => {
    host.create.mockImplementation(async (_repo, { beforeOpen }) => {
      const sessionId = await beforeOpen?.({ workspaceId: "w1", sessionId: "empty" });
      return { workspaceId: "w1", sessionId };
    });
    await open({ repoId: "r1" });
    await type(document.querySelector("textarea"), "Go");
    await actUi(() => button("Start")?.click());
    expect(calls("archive_chat_session")).toEqual([{ sessionId: "empty", autoReplace: false }]);
    expect(await host.create.mock.results[0].value).toEqual({ workspaceId: "w1", sessionId: "lead" });
    expect(useAppStore.getState().leadDraft).toEqual(NEW_LEAD_DRAFT);
    expect(useAppStore.getState().activeModal).toBeNull();
  });

  it("shows the lead when the list was loaded with the empty session first", async () => {
    host.create.mockImplementation(async (_repo, { beforeOpen }) => {
      // The row of the new copy asks for its sessions as soon as it is there.
      useAppStore.getState().setSessionsForWorkspace("w1", [chat("empty")]);
      const sessionId = await beforeOpen?.({ workspaceId: "w1", sessionId: "empty" });
      return { workspaceId: "w1", sessionId };
    });
    await open({ repoId: "r1" });
    await type(document.querySelector("textarea"), "Go");
    await actUi(() => button("Start")?.click());
    const s = useAppStore.getState();
    expect(s.sessionsByWorkspace.w1.map((session) => session.id)).toEqual(["lead"]);
    expect(s.selectedSessionIdByWorkspaceId.w1).toBe("lead");
  });

  it("comes back with the text when the new copy failed", async () => {
    host.create.mockRejectedValue(new Error("no space left"));
    useAppStore.getState().updateLeadDraft({ work: "Again" });
    await open({ repoId: "r1" });
    await actUi(() => button("Start")?.click());
    const s = useAppStore.getState();
    expect(s.activeModal).toBe("startLead");
    expect(String(s.modalData.error)).toContain("no space left");
    expect(s.leadDraft.work).toBe("Again");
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
