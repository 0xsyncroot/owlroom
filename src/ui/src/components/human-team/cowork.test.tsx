// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { Repository, Workspace } from "../../types";
import type { ChatSession } from "../../types/chat";
import type { SessionTagged } from "../../types/claudeTeam";
import { makeEntry } from "../claude-session/testing";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { RemoteScopeSwitches } from "./RemoteScopeSwitches";
import { sessionsToOpen, setScopeRemote } from "./remoteScopes";
import { projectSignal } from "../sessions/sessionRowState";
import { SignalDot } from "../sessions/SessionDot";
import { ProjectMarks, SessionMarks } from "./SessionMarks";
import { TagNotices } from "./TagNotices";
import { useCoworkSync } from "./useCoworkSync";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
  ask: vi.fn<(text: string) => Promise<boolean>>(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: host.ask, message: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, on: (event: { payload: unknown }) => void) => {
    host.listeners.set(name, on);
    return () => host.listeners.delete(name);
  },
}));

const mai = { name: "Mai", role: "BA", color: 2 };
const chat = (id: string, workspace_id: string, over: Partial<ChatSession> = {}) =>
  ({ id, workspace_id, name: id, name_edited: true, status: "Active", ...over }) as ChatSession;
const workspace = (id: string, repository_id: string) =>
  ({ id, repository_id, name: id, status: "Active", remote_connection_id: null }) as Workspace;

const projectDot = (s: AppState) => projectSignal(s, "r1");

function App() {
  useCoworkSync();
  return (
    <>
      <SessionMarks sessionIds="s1,s2" />
      <SignalDot select={projectDot} />
      <ProjectMarks repoId="r1" />
      <TagNotices />
    </>
  );
}

let settings: Record<string, string>;
let answers: Record<string, unknown>;
const played = () => host.invoke.mock.calls.filter(([command]) => command === "play_notification_sound");
const tag = (over: Partial<SessionTagged> = {}) =>
  actUi(() =>
    host.listeners.get("claude-session-tagged")?.({
      payload: {
        chat_session_id: "s2",
        workspace_id: "w1",
        connection_id: "c1",
        by: { name: "Hung", color: 1 },
        text: "@Mai which rate?",
        ...over,
      } satisfies SessionTagged,
    }),
  );
const dots = (container: HTMLElement) =>
  [...container.querySelectorAll('[aria-label="You are tagged here"]')].length;

beforeEach(() => {
  settings = {};
  answers = { list_shared_workspaces: [], list_shared_projects: [] };
  host.ask.mockReset().mockResolvedValue(true);
  host.invoke.mockReset().mockImplementation(async (command, args) => {
    if (command === "get_app_setting") return settings[String(args?.key)] ?? null;
    const answer = answers[command];
    if (answer instanceof Error) throw String(answer.message);
    return answer ?? null;
  });
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  useAppStore.setState({
    repositories: [{ id: "r1", name: "Shop" } as Repository],
    workspaces: [workspace("w1", "r1"), workspace("w2", "r1")],
    sessionsByWorkspace: { w1: [chat("s1", "w1"), chat("s2", "w1")] },
    claudeSessions: {},
    claudeTagged: {},
    claudeTagNotices: [],
    remoteScopes: null,
    localServerRunning: true,
    selectedWorkspaceId: null,
    selectedSessionIdByWorkspaceId: {},
    toasts: [],
  });
});
afterEach(async () => {
  await cleanupUi();
  vi.restoreAllMocks();
});

describe("waiting for people", () => {
  it("shows everybody who a session waits for, and nothing when nobody", async () => {
    const { container } = await renderUi(<SessionMarks sessionIds="s1,s2" />);
    expect(container.innerHTML).toBe("");
    await actUi(() =>
      useAppStore.getState().replaceClaudeSessions(null, [
        makeEntry({ chat_session_id: "s1", waiting_for: [mai] }),
        makeEntry({ chat_session_id: "s2", waiting_for: [mai, { name: "Hieu", role: "" }] }),
      ]),
    );
    await vi.waitFor(() =>
      expect(container.querySelector('[aria-label="Waiting for Mai - BA, Hieu"]')).not.toBeNull(),
    );
    expect(dots(container)).toBe(0);
  });
});

describe("tags", () => {
  it("marks the row and the folded project, tells once with a sound, and a click goes there", async () => {
    const { container } = await renderUi(<App />);
    await tag();
    await tag({ text: "@Mai still there?" });
    await vi.waitFor(() => expect(dots(container)).toBe(2));
    const notices = [...container.querySelectorAll<HTMLElement>('[role="status"] button')];
    expect(container.querySelector('[role="status"]')?.textContent).toBe(
      "HHung tagged you in s2@Mai still there?",
    );
    await vi.waitFor(() => expect(played()).toHaveLength(2));
    await actUi(() => notices[0].click());
    expect(useAppStore.getState().selectedSessionIdByWorkspaceId.w1).toBe("s2");
    expect(useAppStore.getState().claudeTagNotices).toEqual([]);
    await vi.waitFor(() => expect(dots(container)).toBe(0));
  });

  it("says nothing about a session that is on screen", async () => {
    useAppStore.setState({
      selectedWorkspaceId: "w1",
      selectedSessionIdByWorkspaceId: { w1: "s2" },
    });
    const { container } = await renderUi(<App />);
    await tag();
    expect(dots(container)).toBe(0);
    expect(useAppStore.getState().claudeTagNotices).toEqual([]);
    expect(played()).toEqual([]);
  });

  it("leaves the toast to the system while the window is hidden", async () => {
    const { container } = await renderUi(<App />);
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    await tag();
    expect(useAppStore.getState().claudeTagNotices).toEqual([]);
    expect(useAppStore.getState().claudeTagged).toEqual({ s2: "w1" });
    expect(played()).toEqual([]);
    expect(container).toBeTruthy();
  });

  it("leaves the sound to the system while another app is in front", async () => {
    await renderUi(<App />);
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    await tag();
    expect(useAppStore.getState().claudeTagNotices).toHaveLength(1);
    expect(played()).toEqual([]);
  });

  it("is quiet when sounds are off, and for a question that has rung already", async () => {
    await renderUi(<App />);
    settings.notification_sound_ask = "None";
    await tag();
    settings = { cesp_muted: "true" };
    await tag();
    settings = {};
    await tag({ by: null, connection_id: null });
    await actUi(() => {});
    expect(played()).toEqual([]);
    expect(useAppStore.getState().claudeTagNotices).toHaveLength(1);
  });

  it("rings for a session under a lead, which made no sound of its own", async () => {
    useAppStore.setState({
      sessionsByWorkspace: { w1: [chat("s1", "w1"), chat("s2", "w1", { parent_session_id: "s1" })] },
    });
    await renderUi(<App />);
    await tag({ by: null, connection_id: null });
    await vi.waitFor(() => expect(played()).toHaveLength(1));
  });

  it("follows what the machine says, but not back to a tag that was seen", async () => {
    await renderUi(<App />);
    const say = (tagged: boolean, rows = 24) =>
      actUi(() =>
        useAppStore.getState().replaceClaudeSessions(null, [
          makeEntry({ chat_session_id: "s2", tagged, rows }),
        ]),
      );
    await say(true);
    expect(useAppStore.getState().claudeTagged).toEqual({ s2: "w1" });
    await actUi(() => {
      useAppStore.getState().selectWorkspace("w1");
      useAppStore.getState().selectSession("w1", "s2");
    });
    expect(useAppStore.getState().claudeTagged).toEqual({});
    await say(true, 30);
    expect(useAppStore.getState().claudeTagged).toEqual({});
  });
});

describe("Remote for all", () => {
  const switches = (container: HTMLElement) => [
    ...container.querySelectorAll<HTMLButtonElement>('[role="switch"]'),
  ];
  const scoped = () => (
    <>
      <App />
      <RemoteScopeSwitches workspaceId="w1" />
    </>
  );

  it("isn't offered by an app that can't", async () => {
    answers.list_shared_projects = new Error("Command list_shared_projects not found");
    const { container } = await renderUi(scoped());
    expect(switches(container)).toEqual([]);
  });

  it("names the sessions that others will see before it turns on", async () => {
    useAppStore.setState({
      claudeSessions: { s1: makeEntry({ chat_session_id: "s1", shared: true }) },
    });
    const { container } = await renderUi(scoped());
    expect(sessionsToOpen(useAppStore.getState(), { kind: "workspaces", id: "w1" })).toEqual(["s2"]);
    host.ask.mockResolvedValueOnce(false);
    await actUi(() => switches(container)[0].click());
    expect(host.ask.mock.lastCall?.[0]).toContain("Others will now also see: s2");
    expect(useAppStore.getState().remoteScopes?.workspaces).toEqual([]);
    await actUi(() => switches(container)[0].click());
    expect(host.invoke).toHaveBeenCalledWith("set_workspace_shared", {
      workspaceId: "w1",
      shared: true,
    });
    expect(useAppStore.getState().remoteScopes?.workspaces).toEqual(["w1"]);
    // Off works at once.
    host.ask.mockClear();
    await actUi(() => switches(container)[0].click());
    expect(host.ask).not.toHaveBeenCalled();
    expect(useAppStore.getState().remoteScopes?.workspaces).toEqual([]);
  });

  it("marks the project, and its switch decides for the workspace", async () => {
    const { container } = await renderUi(scoped());
    await actUi(() =>
      host.listeners.get("claude-project-shared")?.({ payload: { repository_id: "r1", shared: true } }),
    );
    const [ofWorkspace, ofProject] = switches(container);
    expect([ofWorkspace.disabled, ofWorkspace.ariaChecked ?? ofWorkspace.getAttribute("aria-checked")]).toEqual([true, "true"]);
    expect(ofProject.getAttribute("aria-checked")).toBe("true");
    await vi.waitFor(() =>
      expect(
        container.querySelector('[aria-label="Remote is on for all sessions in this project"]'),
      ).not.toBeNull(),
    );
  });

  it("stays off and says so when it failed", async () => {
    await renderUi(scoped());
    answers.set_project_shared = new Error("busy");
    await setScopeRemote({ kind: "projects", id: "r1" }, true);
    expect(useAppStore.getState().remoteScopes?.projects).toEqual([]);
    expect(useAppStore.getState().toasts[0].message).toBe("Remote did not change. Try again.");
  });
});
