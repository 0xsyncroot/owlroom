// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({
  open: vi.fn(),
  rendered: [] as string[],
  list: vi.fn(),
  rename: vi.fn(),
  share: vi.fn(),
  stopClaude: vi.fn(),
  stopAgent: vi.fn(),
  restart: vi.fn(),
  ask: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: calls.ask }));
vi.mock("../claude-session/restartClaudeSession", () => ({ restartClaudeSession: calls.restart }));
vi.mock("../../services/tauri/metrics", () => ({
  getDashboardMetrics: vi.fn(() => new Promise(() => {})),
  getAnalyticsMetrics: vi.fn(() => new Promise(() => {})),
  getWorkspaceUsageTotals: vi.fn(() => Promise.reject(new Error("unavailable"))),
  getUsageBreakdown: vi.fn(() => new Promise(() => {})),
}));
vi.mock("../../services/tauri/chatSessions", async (original) => ({
  ...(await original<typeof import("../../services/tauri/chatSessions")>()),
  listChatSessions: calls.list,
  renameChatSession: calls.rename,
}));
vi.mock("../../services/tauri/claudeSession", async (original) => ({
  ...(await original<typeof import("../../services/tauri/claudeSession")>()),
  setClaudeSessionShared: calls.share,
  stopClaudeSession: calls.stopClaude,
}));
vi.mock("../../services/tauri/chat", async (original) => ({
  ...(await original<typeof import("../../services/tauri/chat")>()),
  stopAgent: calls.stopAgent,
}));
vi.mock("../claude-session/openSessionTerminal", () => ({ openSessionTerminal: calls.open }));
// Every render of a session row asks for its word once.
vi.mock("./sessionText", async (original) => {
  const real = await original<typeof import("./sessionText")>();
  return {
    ...real,
    rowWord: (...args: Parameters<typeof real.rowWord>) => {
      calls.rendered.push((args[2] as unknown as { id: string }).id);
      return real.rowWord(...args);
    },
  };
});

import "../../i18n";
import { PACE_MS } from "../../hooks/usePacedStore";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeSessionEntry } from "../../types/claudeSession";
import type { Workspace } from "../../types/workspace";
import type { Repository } from "../../types/repository";
import type { ChatMessage, ChatSession } from "../../types/chat";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { DashboardHeader } from "./DashboardHeader";
import { SessionsOverview } from "./SessionsOverview";

function makeWorkspace(id: string, overrides: Partial<Workspace> = {}): Workspace {
  return {
    id,
    repository_id: "r1",
    name: `ws-${id}`,
    branch_name: `branch-${id}`,
    worktree_path: null,
    status: "Active",
    agent_status: "Idle",
    status_line: "",
    created_at: "2026-01-01T00:00:00Z",
    sort_order: 0,
    input_values: null,
    remote_connection_id: null,
    ...overrides,
  };
}

function makeSession(id: string, wsId: string, overrides: Partial<ChatSession> = {}): ChatSession {
  return {
    id,
    workspace_id: wsId,
    session_id: null,
    name: `session-${id}`,
    name_edited: false,
    turn_count: 0,
    sort_order: 0,
    status: "Active",
    created_at: "2026-01-01T00:00:00Z",
    archived_at: null,
    cli_invocation: null,
    agent_status: "Idle",
    needs_attention: false,
    attention_kind: null,
    ...overrides,
  };
}

function makeClaude(id: string, wsId: string, overrides: Partial<ClaudeSessionEntry> = {}): ClaudeSessionEntry {
  return {
    chat_session_id: id,
    workspace_id: wsId,
    pty_id: 1,
    state: "running",
    shared: false,
    cols: 80,
    rows: 24,
    viewers: [],
    typing: [],
    last_send: null,
    waiting: null,
    state_since_ms: Date.now() - 5 * 60_000,
    started_at_ms: Date.now() - 5 * 60_000,
    connectionId: null,
    ...overrides,
  } as ClaudeSessionEntry;
}

const workspaces = [
  makeWorkspace("a"),
  makeWorkspace("b"),
  makeWorkspace("c", { agent_status: "Running" }),
  makeWorkspace("quiet"),
];
const agentQuestions = {
  sa: {
    sessionId: "sa",
    toolUseId: "t1",
    questions: [{ question: "Which database should I use?", options: [] }],
  },
};
const planApprovals = {
  sb: {
    sessionId: "sb",
    toolUseId: "t2",
    planFilePath: null,
    allowedPrompts: [],
    planContent: "# Migrate the settings table.\n\n1. Add the column.",
  },
};

const initial = useAppStore.getState();
const selectWorkspace = vi.fn();

beforeEach(() => {
  for (const fn of [calls.open, calls.list, calls.rename, calls.share, calls.stopClaude, calls.stopAgent, calls.restart, calls.ask]) {
    fn.mockReset().mockResolvedValue(undefined);
  }
  calls.rendered.length = 0;
  selectWorkspace.mockReset();
  useAppStore.setState({
    repositories: [{ id: "r1", name: "alpha", path: "/tmp/alpha", icon: null } as unknown as Repository],
    workspaces,
    sessionsByWorkspace: {
      // The attention fields the store writes alongside the pending maps.
      a: [makeSession("sa", "a", { needs_attention: true, attention_kind: "Ask" })],
      b: [makeSession("sb", "b", { needs_attention: true, attention_kind: "Plan" })],
      c: [makeSession("sc", "c", { agent_status: "Running" })],
    },
    sessionsLoadedByWorkspace: { a: true, b: true, c: true },
    selectedSessionIdByWorkspaceId: {},
    selectedModelProvider: { sa: "anthropic", sb: "anthropic", sc: "anthropic" },
    agentQuestions,
    planApprovals,
    claudeSessions: {},
    unreadCompletions: new Set<string>(),
    lastMessages: {},
    dashboardGroupBy: "project",
    dashboardCollapsedGroups: {},
    selectWorkspace,
  });
  useAppStore.getState().clearDashboardFilters();
});

afterEach(async () => {
  await cleanupUi();
  useAppStore.setState(initial, true);
});

const LAST_USED = new Map<string, string>();

async function renderOverview() {
  const { container } = await renderUi(
    <SessionsOverview workspaceIds="a,b,c" lastUsedById={LAST_USED} onNewWorkspace={vi.fn()} creating={false} />,
  );
  return container;
}

const button = (root: ParentNode, name: string | RegExp) =>
  [...root.querySelectorAll("button")].find((b) => {
    const label = b.getAttribute("aria-label") ?? b.textContent ?? "";
    return typeof name === "string" ? label === name : name.test(label);
  });
const needsYou = (root: ParentNode) => root.querySelector('ul[aria-label="Needs you"]');
const rowOf = (root: ParentNode, id: string) => root.querySelector(`#dashboard-session-${id}`)?.closest("li");
const rowIds = (root: ParentNode) =>
  [...root.querySelectorAll('[id^="dashboard-session-"]')].map((b) => b.id.replace("dashboard-session-", ""));

describe("Needs you", () => {
  it("is the first group, with each pending question and plan", async () => {
    const root = await renderOverview();
    const list = needsYou(root);
    const text = list?.textContent ?? "";
    expect(root.querySelector("ul")).toBe(list);
    expect(list?.closest("section")?.getAttribute("aria-labelledby")).toBe("dashboard-sessions");
    expect(text).toContain("Which database should I use?");
    expect(text).toContain("Migrate the settings table.");
    expect(rowIds(list!)).toEqual(["sa", "sb"]);
    // Once in the list, not in its project again.
    expect(rowIds(root)).toEqual(["sa", "sb", "sc"]);
    // The group carries the waving needs-you mascot (Mascot board).
    expect(list?.previousElementSibling?.querySelector("img[data-pose]")?.getAttribute("data-pose")).toBe("needs-you");
  });

  it("opens exactly the session that waits, from its name and from its row", async () => {
    // Two sessions in one workspace: only one of them asks.
    useAppStore.setState((s) => ({
      claudeSessions: {
        c1: makeClaude("c1", "c"),
        c2: makeClaude("c2", "c", {
          waiting: { reason: "confirm", detail: "Bash: npm test", since_ms: Date.now() - 4 * 60_000 },
        }),
      },
      sessionsByWorkspace: { ...s.sessionsByWorkspace, c: [makeSession("c1", "c"), makeSession("c2", "c")] },
    }));
    const list = needsYou(await renderOverview())!;
    const first = list.querySelector("li")!;
    expect(first.textContent).toContain("session-c2");
    expect(first.textContent).toContain("npm test");
    expect(first.querySelector('[title="waited 4m"]')?.textContent).toBe("4m");

    await actUi(() => first.querySelector("button")?.click());
    await actUi(() => first.click());
    expect(calls.open.mock.calls).toEqual([
      ["c", "c2"],
      ["c", "c2"],
    ]);
    // It never answers for the person.
    expect(calls.stopClaude).not.toHaveBeenCalled();
  });

  it("is not there when no one is waiting", async () => {
    useAppStore.setState({
      agentQuestions: {},
      planApprovals: {},
      sessionsByWorkspace: { a: [makeSession("sa", "a")], b: [makeSession("sb", "b")] },
    });
    expect(needsYou(await renderOverview())).toBeNull();
  });
});

describe("counts", () => {
  it("shows how many are open and in what state, zeros included", async () => {
    const root = await renderOverview();
    const counts = [...root.querySelectorAll('[role="group"][aria-label="Status"] button')].map((b) => b.textContent);
    expect(counts).toEqual(["3Open", "2Needs you", "1Running", "0Done", "0Failed"]);
  });

  it("narrows the list to a count's sessions and back", async () => {
    const root = await renderOverview();
    expect(rowIds(root).sort()).toEqual(["sa", "sb", "sc"]);
    await actUi(() => button(root, "1Running")?.click());
    expect(button(root, "1Running")?.getAttribute("aria-pressed")).toBe("true");
    expect(rowIds(root)).toEqual(["sc"]);
    expect(button(root, /^Not running/)).toBeUndefined();
    await actUi(() => button(root, "1Running")?.click());
    expect(rowIds(root)).toHaveLength(3);
    expect(button(root, /^Not running/)).toBeDefined();
  });
});

describe("session list", () => {
  it("renders rows with localized state words", async () => {
    const root = await renderOverview();
    const text = root.textContent ?? "";
    expect(text).toContain("session-sa");
    // Never the folder's name: the branch says where it works.
    expect(text).not.toContain("ws-a");
    expect(text).toContain("branch-a");
    expect(text).toContain("Needs you");
    expect(text).toContain("Running");
    // No raw i18n keys leak through.
    expect(text).not.toMatch(/\b(filter|agent_status|summary|group|count|need|claude|menu)_[a-z_]+/);
  });

  it("shows the newest prompt of a Claude session unless it waits, and takes its new name", async () => {
    const thuy = { id: 1, at_ms: 0, name: "Mai", role: "BA", preview: "Thêm ô tìm kiếm" };
    useAppStore.setState((s) => ({
      coworkIdentity: { name: "Minh", role: "", emoji: "", machine_name: "PC" },
      claudeSessions: {
        c1: makeClaude("c1", "c", { last_prompt: thuy }),
        c2: makeClaude("c2", "c", { last_prompt: { ...thuy, name: "Minh", role: "" } }),
        c3: makeClaude("c3", "c", {
          last_prompt: thuy,
          waiting: { reason: "confirm", detail: "Bash: npm test", since_ms: 0 },
        }),
      },
      sessionsByWorkspace: { ...s.sessionsByWorkspace, c: ["c1", "c2", "c3"].map((id) => makeSession(id, "c")) },
    }));
    const root = await renderOverview();
    expect(rowOf(root, "c1")?.textContent).toContain("Mai: Thêm ô tìm kiếm");
    expect(rowOf(root, "c2")?.textContent).toContain("You: Thêm ô tìm kiếm");
    expect(rowOf(root, "c3")?.textContent).toContain("npm test");
    expect(rowOf(root, "c3")?.textContent).not.toContain("tìm kiếm");

    await actUi(() => useAppStore.getState().updateChatSession("c1", { name: "Thêm ô tìm kiếm" }));
    expect(root.querySelector("#dashboard-session-c1")?.textContent).toBe("Thêm ô tìm kiếm");
  });

  it("filters by search and offers Clear filters when nothing matches", async () => {
    const root = await renderOverview();
    await actUi(() => useAppStore.getState().setDashboardQuery("no-such-session"));
    expect(root.textContent).toContain("No sessions match");
    await actUi(() => button(root, "Clear filters")?.click());
    expect(useAppStore.getState().dashboardQuery).toBe("");
    expect(root.textContent).toContain("session-sb");
  });

  it("opens a session from its name, a quiet workspace from its card", async () => {
    const root = await renderOverview();
    const name = root.querySelector<HTMLButtonElement>("#dashboard-session-sc");
    expect(name?.getAttribute("aria-label")).toBe("session-sc, Running, alpha");
    await actUi(() => name?.click());
    expect(calls.open).toHaveBeenCalledWith("c", "sc");

    const quiet = button(root, /^Not running/);
    expect(quiet?.getAttribute("aria-expanded")).toBe("false");
    await actUi(() => quiet?.click());
    await actUi(() => button(root, /ws-quiet/)?.click());
    expect(selectWorkspace).toHaveBeenCalledWith("quiet");
  });

  it("offers machine as a group only while one is connected", async () => {
    const root = await renderOverview();
    const options = () => [...root.querySelectorAll('[role="radio"]')].map((o) => o.textContent);
    expect(options()).not.toContain("Machine");
    await actUi(() => useAppStore.setState({ activeRemoteIds: ["m1"], dashboardGroupBy: "machine" }));
    expect(options()).toContain("Machine");
    expect(root.textContent).toContain("This machine");
    // Disconnected with it still picked: back to projects.
    await actUi(() => useAppStore.setState({ activeRemoteIds: [] }));
    expect(root.textContent).not.toContain("This machine");
    expect(root.querySelector('[role="radio"][aria-checked="true"]')?.textContent).toBe("Project");
  });

  it("says when nothing is running and opens the quiet workspaces", async () => {
    useAppStore.setState({
      workspaces: [makeWorkspace("quiet")],
      agentQuestions: {},
      planApprovals: {},
      sessionsByWorkspace: {},
    });
    const root = await renderOverview();
    expect(root.textContent).toContain("Nothing is running");
    expect(button(root, /^Not running/)?.getAttribute("aria-expanded")).toBe("true");
    expect(button(root, /ws-quiet/)).toBeDefined();
  });

  it("shows what was last sent to a session that doesn't run", async () => {
    const sent = (name: string, sent_at_ms: number) =>
      ({ workspace_id: "quiet", sent_at_ms, name, role: "BA", text: "Fix the **invoice**" });
    const nextBeat = () => actUi(() => new Promise<void>((done) => setTimeout(done, PACE_MS + 20)));
    useAppStore.setState({
      workspaces: [makeWorkspace("quiet")],
      sessionsByWorkspace: {},
      agentQuestions: {},
      planApprovals: {},
      coworkIdentity: { name: "Long", role: "", emoji: "", machine_name: "pc" },
    });
    const root = await renderOverview();
    const card = () => button(root, /ws-quiet/)?.textContent;
    expect(card()).toContain("No messages yet");
    const { setClaudeLastPrompts } = useAppStore.getState();
    await actUi(() => setClaudeLastPrompts([sent("Mai", 2)]));
    await actUi(() => setClaudeLastPrompts([sent("Lan", 1)]));
    await nextBeat();
    expect(card()).toContain("Mai: Fix the invoice");
    await actUi(() => setClaudeLastPrompts([sent("Long", 3)]));
    await nextBeat();
    expect(card()).toContain("You: Fix the invoice");
  });

  it("re-renders only the row whose session changed, among 30", async () => {
    // A second change soon after the first shows with the next beat.
    const nextBeat = () => actUi(() => new Promise<void>((done) => setTimeout(done, PACE_MS + 20)));
    const ids = Array.from({ length: 30 }, (_, i) => `s${i}`);
    useAppStore.setState({
      workspaces: ids.map((id) => makeWorkspace(`w-${id}`)),
      sessionsByWorkspace: Object.fromEntries(ids.map((id) => [`w-${id}`, [makeSession(id, `w-${id}`)]])),
      sessionsLoadedByWorkspace: Object.fromEntries(ids.map((id) => [`w-${id}`, true])),
      claudeSessions: Object.fromEntries(ids.map((id) => [id, makeClaude(id, `w-${id}`)])),
      agentQuestions: {},
      planApprovals: {},
    });
    // The first shared one and the first message would add a column to all.
    useAppStore.setState((s) => ({
      lastMessages: { s0: { role: "Assistant", content: "Done." } as ChatMessage },
      claudeSessions: { ...s.claudeSessions, s0: { ...s.claudeSessions.s0, shared: true } },
    }));
    const root = await renderOverview();
    expect(rowIds(root)).toHaveLength(30);

    calls.rendered.length = 0;
    await actUi(() =>
      useAppStore.setState((s) => ({
        claudeSessions: { ...s.claudeSessions, s7: { ...s.claudeSessions.s7, shared: true } },
      })),
    );
    expect(new Set(calls.rendered)).toEqual(new Set(["s7"]));

    calls.rendered.length = 0;
    await actUi(() => useAppStore.setState((s) => ({
      lastMessages: { ...s.lastMessages, s3: { role: "Assistant", content: "Tests pass." } as ChatMessage },
    })));
    await nextBeat();
    expect(new Set(calls.rendered)).toEqual(new Set(["s3"]));
    expect(rowOf(root, "s3")?.textContent).toContain("Tests pass.");

    // Typing and resizing are news for the session's own view only.
    calls.rendered.length = 0;
    await actUi(() =>
      useAppStore.setState((s) => ({
        claudeSessions: { ...s.claudeSessions, s7: { ...s.claudeSessions.s7, typing: ["x"], cols: 120 } },
      })),
    );
    await nextBeat();
    expect(calls.rendered).toEqual([]);
  });

  it("scrolls by itself and never moves a row under the pointer", async () => {
    const root = await renderOverview();
    const pane = root.querySelector("ul")!.closest<HTMLElement>("[data-level]")!;
    const pointer = (type: string) =>
      actUi(() => pane.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerType: "mouse" })));
    const nextBeat = () => actUi(() => new Promise<void>((done) => setTimeout(done, PACE_MS + 20)));

    await pointer("pointerover");
    await actUi(() =>
      useAppStore.setState((s) => ({
        agentQuestions: {},
        sessionsByWorkspace: {
          ...s.sessionsByWorkspace,
          a: [makeSession("sa", "a", { agent_status: "Running" })],
        },
      })),
    );
    await nextBeat();
    expect(rowIds(root)).toEqual(["sa", "sb", "sc"]);
    expect(rowOf(root, "sa")?.textContent).toContain("Running");
    expect(needsYou(root)?.contains(rowOf(root, "sa")!)).toBe(true);
    await pointer("pointerout");
    expect(rowIds(needsYou(root)!)).toEqual(["sb"]);
  });

  it("shows only the columns that say something", async () => {
    const root = await renderOverview();
    const cells = () => rowOf(root, "sc")?.childElementCount;
    const before = cells()!;
    await actUi(() =>
      useAppStore.setState({ workspaceMetrics: { c: { additions: 4, deletions: 0 } as never } }),
    );
    await actUi(() => new Promise<void>((done) => setTimeout(done, PACE_MS + 20)));
    expect(cells()).toBe(before + 1);
    expect(rowOf(root, "sc")?.textContent).toContain("+4");
  });

  it("redraws a session that prints at most four times a second", async () => {
    const root = await renderOverview();
    calls.rendered.length = 0;
    const started = performance.now();
    let writes = 0;
    while (performance.now() - started < 600) {
      const text = `line ${++writes}`;
      await actUi(async () => {
        useAppStore.setState({ lastMessages: { sc: { role: "Assistant", content: text } as ChatMessage } });
        await new Promise((done) => setTimeout(done, 10));
      });
    }
    const beats = Math.ceil((performance.now() - started) / PACE_MS) + 1;
    expect(writes).toBeGreaterThan(beats);
    expect(calls.rendered.length).toBeLessThanOrEqual(beats);
    // Nothing is lost: the last line shows with the next beat.
    await actUi(() => new Promise<void>((done) => setTimeout(done, PACE_MS + 20)));
    expect(rowOf(root, "sc")?.textContent).toContain(`line ${writes}`);
  });
});

describe("row menu", () => {
  const items = () =>
    [...document.querySelectorAll('[role="menu"] [role="menuitem"]')].map((i) => i.textContent);
  const choose = (label: string) =>
    actUi(() =>
      [...document.querySelectorAll<HTMLElement>('[role="menu"] [role="menuitem"]')]
        .find((i) => i.textContent === label)
        ?.click(),
    );

  beforeEach(() => {
    useAppStore.setState((s) => ({
      workspaces: [...s.workspaces, makeWorkspace("far", { remote_connection_id: "m1" })],
      claudeSessions: {
        sc: makeClaude("sc", "c"),
        sf: makeClaude("sf", "far", { connectionId: "m1", shared: true }),
      },
    }));
  });

  it("opens the session's Remote panel while this machine isn't shared", async () => {
    useAppStore.setState({ localServerRunning: false });
    const root = await renderOverview();
    await actUi(() => button(root, "Actions for session-sc")?.click());
    await choose("Turn on Remote");
    expect(calls.share).not.toHaveBeenCalled();
    expect(calls.open).toHaveBeenCalledWith("c", "sc");
    expect(useAppStore.getState().remotePanelAsked).toBe("sc");
    useAppStore.setState({ remotePanelAsked: null });
  });

  it("turns Remote on for a local Claude session, and stops it", async () => {
    useAppStore.setState({ localServerRunning: true });
    const root = await renderOverview();
    await actUi(() => button(root, "Actions for session-sc")?.click());
    // Opening the menu is not opening the session.
    expect(calls.open).not.toHaveBeenCalled();
    expect(items()).toEqual(["Open", "Turn on Remote", "Rename", "Restart", "Stop"]);
    await choose("Turn on Remote");
    expect(calls.share).toHaveBeenCalledWith("sc", true);

    await actUi(() => button(root, "Actions for session-sc")?.click());
    await choose("Stop");
    expect(calls.stopClaude).toHaveBeenCalledWith("sc");
    expect(calls.stopAgent).not.toHaveBeenCalled();
    // Alone in it: nobody to warn.
    expect(calls.ask).not.toHaveBeenCalled();
  });

  it("restarts Claude and shows it", async () => {
    const root = await renderOverview();
    await actUi(() => button(root, "Actions for session-sc")?.click());
    await choose("Restart");
    expect(calls.restart).toHaveBeenCalledWith("sc");
    expect(calls.open).toHaveBeenCalledWith("c", "sc");
  });

  it("asks before ending a session someone else is in", async () => {
    useAppStore.setState((s) => ({
      claudeSessions: {
        ...s.claudeSessions,
        sc: makeClaude("sc", "c", {
          shared: true,
          viewers: [
            { id: "local", name: "Me", role: "" },
            { id: "x", name: "An", role: "" },
          ],
        }),
      },
    }));
    calls.ask.mockResolvedValue(false);
    const root = await renderOverview();
    for (const action of ["Stop", "Restart"]) {
      await actUi(() => button(root, "Actions for session-sc")?.click());
      await choose(action);
    }
    expect(calls.ask).toHaveBeenCalledTimes(2);
    expect(calls.stopClaude).not.toHaveBeenCalled();
    expect(calls.restart).not.toHaveBeenCalled();

    calls.ask.mockResolvedValue(true);
    await actUi(() => button(root, "Actions for session-sc")?.click());
    await choose("Stop");
    expect(calls.stopClaude).toHaveBeenCalledWith("sc");
  });

  it("offers sharing neither for another machine's session nor for other agents", async () => {
    const root = await renderOverview();
    await actUi(() => button(root, "Actions for ws-far")?.click());
    expect(items()).toEqual(["Open", "Rename", "Restart", "Stop"]);
    await actUi(() => button(root, "Actions for session-sa")?.click());
    expect(items()).toEqual(["Open", "Rename", "Stop"]);
    await choose("Stop");
    expect(calls.stopAgent).toHaveBeenCalledWith("sa");
  });

  it("renames in place, and says when that fails", async () => {
    const root = await renderOverview();
    const rename = async (name: string) => {
      await actUi(() => button(root, /^Actions for/)?.click());
      await choose("Rename");
      const input = root.querySelector<HTMLInputElement>("li input")!;
      await actUi(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, name);
        input.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await actUi(() => {
        input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      });
    };
    await rename("Pick a database");
    expect(calls.rename).toHaveBeenCalledExactlyOnceWith("sa", "Pick a database");
    expect(rowOf(root, "sa")?.textContent).toContain("Pick a database");

    calls.rename.mockRejectedValue(new Error("offline"));
    await rename("Another name");
    expect(rowOf(root, "sa")?.textContent).toContain("Pick a database");
    expect(useAppStore.getState().toasts.at(-1)?.message).toBe("The name did not change. Try again.");
    expect(calls.open).not.toHaveBeenCalled();
  });
});

describe("Usage", () => {
  it("folds away, with its range, and stays folded for the window", async () => {
    const root = await renderOverview();
    const toggle = () => root.querySelector<HTMLButtonElement>("#dashboard-usage");
    expect(toggle()?.getAttribute("aria-expanded")).toBe("true");
    expect(root.querySelector('[aria-label="Time range"]')).not.toBeNull();
    await actUi(() => toggle()?.click());
    expect(root.querySelector("#dashboard-usage-body")).toBeNull();
    expect(root.querySelector('[aria-label="Time range"]')).toBeNull();
    await cleanupUi();
    const again = await renderOverview();
    expect(again.querySelector("#dashboard-usage")?.getAttribute("aria-expanded")).toBe("false");
  });
});

describe("DashboardHeader mascot", () => {
  it.each(["idle", "working", "done"] as const)("shows the %s pose it is given", async (pose) => {
    const { container } = await renderUi(
      <DashboardHeader runningCount={pose === "working" ? 1 : 0} needYouCount={0} mascot={pose} />,
    );
    const img = container.querySelector("img[data-pose]");
    expect(img?.getAttribute("data-pose")).toBe(pose);
    // No taller than the title row's button.
    expect(img?.getAttribute("width")).toBe("32");
  });

  it("defaults to idle", async () => {
    const { container } = await renderUi(<DashboardHeader runningCount={0} needYouCount={0} />);
    expect(container.querySelector("img[data-pose]")?.getAttribute("data-pose")).toBe("idle");
  });

  it("announces the counts politely instead of showing them twice", async () => {
    const { container } = await renderUi(<DashboardHeader runningCount={3} needYouCount={1} />);
    expect(container.querySelector('[aria-live="polite"]')?.textContent).toBe("3 agents running, 1 needs you.");
  });
});
