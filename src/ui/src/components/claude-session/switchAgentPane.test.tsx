// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatPage } from "../../types/claudeChat";
import type {
  LiveClaudeSession,
  SessionAgent,
  SessionAgentChoice,
  SessionAgents,
} from "../../types/claudeSession";
import type { ChatSession } from "../../types/chat";
import { note, page, prompt, question, text } from "../claude-chat/testing";
import { formatTime } from "../scheduler/calendarFormat";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { cleanupUi, renderUi } from "../ui/test-render";
import { ClaudeSessionPane } from "./ClaudeSessionPane";
import { makeEntry } from "./testing";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
  Channel: class {
    onmessage: (raw: number[]) => void = () => {};
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("./useStays", () => ({ useStays: () => true }));
vi.mock("../terminal/createTerminalView", () => ({
  getRootZoom: () => 1,
  terminalFontFamily: () => "monospace",
  createTerminalView: (container: HTMLElement) => {
    const textarea = document.createElement("textarea");
    container.append(textarea);
    const off = { dispose: () => {} };
    return {
      term: {
        cols: 80,
        rows: 24,
        options: {},
        modes: { bracketedPasteMode: true },
        textarea,
        onData: () => off,
        onWriteParsed: () => off,
        write: (_: unknown, done?: () => void) => done?.(),
        focus: () => textarea.focus(),
        resize: () => {},
        hasSelection: () => false,
        dispose: () => {},
      },
      fit: { proposeDimensions: () => ({ cols: 100, rows: 30 }) },
      search: { clearDecorations: () => {} },
      handleCopy: () => {},
      fontReady: Promise.resolve(),
    };
  },
}));

const HISTORY = {} as Omit<
  Parameters<typeof ClaudeSessionPane>[0],
  "sessionId" | "workspaceId" | "isRemote" | "environmentError" | "onRetryEnvironment"
>;
const HOUR = 3_600_000;

/** What the host knows, and does with a switch. */
let holder: SessionAgent;
let live: LiveClaudeSession;
let chat: ClaudeChatPage;
let known: Partial<Record<SessionAgent, Partial<SessionAgentChoice>>>;
let backMs: number | null;
let busy: string | null;
let openFails: string | null;
/** Before the old process is over, and before the switch is done: the host
 *  may take seconds for each. */
let untilEnd: Promise<void> | null;
let untilSwitched: Promise<void> | null;

const store = () => useAppStore.getState();
const settle = () => act(async () => void (await new Promise((done) => setTimeout(done, 5))));
const shown = () => document.body.textContent ?? "";
const buttons = () => [...document.querySelectorAll("button")];
const nameOf = (b: Element) => b.getAttribute("aria-label") ?? b.textContent;
const button = (name: string) => {
  const found = buttons().find((b) => nameOf(b) === name);
  if (!found) throw new Error(`no button ${name} in: ${shown()}`);
  return found;
};
const has = (name: string) => buttons().some((b) => nameOf(b) === name);
const click = async (name: string) => {
  await act(async () => button(name).click());
  await settle();
};
const box = () => document.querySelector<HTMLTextAreaElement>("textarea[data-chat-input]");
const calls = (command: string) =>
  host.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

const agentsNow = (): SessionAgents => ({
  agents: (["claude", "codex", "antigravity"] as const).map((agent) => ({
    agent,
    is_current: agent === holder,
    installed: true,
    blocked: null,
    limited: false,
    limited_until_ms: null,
    ...known[agent],
  })),
  claude_is_back_ms: backMs,
});

const show = async (isRemote = false) => {
  const ui = await renderUi(
    <ClaudeSessionPane
      sessionId="s1"
      workspaceId="w1"
      isRemote={isRemote}
      environmentError={null}
      onRetryEnvironment={() => {}}
      {...HISTORY}
    />,
  );
  await settle();
  return ui;
};
/** What the host tells about the conversation. */
const tell = async (over: Partial<Pick<ClaudeChatPage, "ask" | "limit" | "model">>) => {
  chat = { ...chat, ...over };
  await act(async () => store().updateClaudeChat("s1", (now) => ({ ...now!, ...over }) as typeof now & object));
  await settle();
};
const change = async (over: Partial<LiveClaudeSession>) => {
  live = { ...live, ...over };
  await act(async () => store().applyClaudeSessionChanged(live));
  await settle();
};

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.spyOn(console, "error").mockImplementation(() => {});
  const { connectionId: _, ...session } = makeEntry({
    chat_session_id: "s1",
    workspace_id: "w1",
    permission_mode: "bypass",
  });
  live = session;
  holder = "claude";
  chat = page({ started: true, entries: [prompt("p1", "hello"), text("t1", "hi there")] });
  known = {};
  backMs = null;
  busy = null;
  openFails = null;
  untilEnd = null;
  untilSwitched = null;
  host.invoke.mockReset().mockImplementation(async (command, args) => {
    switch (command) {
      case "open_claude_session":
        if (openFails && holder !== "claude") throw openFails;
        // Each run has a process of its own, by which late news is told apart.
        if (!store().claudeSessions.s1) live = { ...live, pty_id: live.pty_id + 1 };
        live = { ...live, agent: holder, state: "idle", waiting: null };
        return { session: live, reused: false };
      case "join_claude_session":
        return live;
      case "get_session_agents":
        return agentsNow();
      case "switch_session_agent":
        if (busy && !args?.stopWork) throw `AGENT_IS_BUSY:${busy}`;
        await untilEnd;
        holder = args?.agent as SessionAgent;
        chat = { ...chat, limit: undefined, entries: [...chat.entries, note("n1", { note: "agent", text: holder })] };
        store().endClaudeSession("s1", { kind: "exited", code: 0 });
        await untilSwitched;
        return null;
      case "open_claude_chat":
        return chat;
      case "list_claude_session_activity":
        return { entries: [], more: false };
      default:
        return command.includes("pinned_prompts") || command.includes("slash") ? [] : null;
    }
  });
  useAppStore.setState({
    workspaces: [makeWorkspace("w1")],
    sessionsByWorkspace: {
      w1: [{ id: "s1", workspace_id: "w1", name: "Cart", status: "Active" } as ChatSession],
    },
    selectedSessionIdByWorkspaceId: { w1: "s1" },
    selectedWorkspaceId: "w1",
    claudeSessions: {},
    claudeSessionEnds: {},
    claudeSessionLastExit: {},
    claudeStopsAsked: {},
    claudeRestarting: {},
    claudeChats: {},
    claudeViews: {},
    claudeNotSent: {},
    claudePendingPrompts: {},
    claudeDefaultView: "chat",
    chatDrafts: {},
    chatInputPrefill: null,
    queuedMessages: {},
    chatMessages: {},
    sessionAgents: {},
    sessionHolders: {},
    sessionSwitchAsked: {},
    sessionHandOvers: {},
    sessionCardsClosed: {},
    toasts: [],
  });
});
afterEach(cleanupUi);

const inMenu = async (name: string) => {
  await click(store().sessionHolders.s1 === "codex" ? "Codex" : "Claude");
  await click(name);
};

describe("a session that goes to another agent", () => {
  it("reads as it always did while Claude has it", async () => {
    await show();
    await change({ agent: "claude" });
    expect(box()?.getAttribute("aria-label")).toBe("Message Claude");
    expect(document.querySelector("section")?.getAttribute("aria-label")).toBe("Claude session");
  });

  it("opens with the new one, which then has the name everywhere", async () => {
    await show();
    await act(async () => store().setChatDraft("s1", "half a thought"));
    await inMenu("Codex");
    await vi.waitFor(() => expect(store().sessionHandOvers).toEqual({}));
    await settle();
    expect(calls("open_claude_session").length + calls("join_claude_session").length).toBeGreaterThan(1);
    expect(store().claudeSessions.s1.agent).toBe("codex");
    expect(box()?.getAttribute("aria-label")).toBe("Message Codex");
    expect(document.querySelector("section")?.getAttribute("aria-label")).toBe("Codex session");
    expect(shown()).toContain("hi there");
    expect(shown()).toContain("Codex continues from here");
    expect(store().chatDrafts.s1).toBe("half a thought");
  });

  it("says that it hands over, and takes text meanwhile", async () => {
    await show();
    const doSwitch = host.invoke.getMockImplementation()!;
    let finish = () => {};
    host.invoke.mockImplementation(async (command, args) => {
      if (command === "switch_session_agent") await new Promise<void>((done) => (finish = done));
      return doSwitch(command, args);
    });
    await inMenu("Codex");
    expect(shown()).toContain("Handing over to Codex");
    expect(box()?.disabled ?? true).toBe(false);
    await act(async () => finish());
    await vi.waitFor(() => expect(store().sessionHandOvers).toEqual({}));
    await settle();
    expect(shown()).not.toContain("Handing over");
  });

  it("asks before it stops work, and the choice to stay changes nothing", async () => {
    await show();
    busy = "working";
    await change({ state: "running" });
    await inMenu("Codex");
    expect(shown()).toContain("Claude is still working");
    expect(shown()).toContain("Switching to Codex stops it.");
    expect(document.activeElement).toBe(button("Stay with Claude"));
    await act(async () => {
      document.activeElement?.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
      );
    });
    await settle();
    expect(has("Stay with Claude")).toBe(false);
    expect(document.activeElement).toBe(box());
    expect(holder).toBe("claude");
    // The Escape that stops Claude is another one.
    expect(calls("interrupt_claude_session")).toEqual([]);
  });

  it("stops it when the person says so", async () => {
    await show();
    busy = "background";
    await inMenu("Codex");
    expect(shown()).toContain("Claude still has background tasks");
    await click("Stop and switch");
    expect(calls("switch_session_agent").at(-1)).toMatchObject({ agent: "codex", stopWork: true });
    expect(holder).toBe("codex");
  });

  it("keeps the question when Claude finishes meanwhile", async () => {
    await show();
    busy = "working";
    await change({ state: "running" });
    await inMenu("Codex");
    busy = null;
    await change({ state: "idle" });
    expect(shown()).toContain("Claude has finished");
    expect(holder).toBe("claude");
    await click("Use Codex");
    expect(calls("switch_session_agent").at(-1)).toMatchObject({ stopWork: false });
    expect(holder).toBe("codex");
  });

  it("says why the new one could not start, and goes back to Claude", async () => {
    await show();
    openFails = "The screen could not be opened";
    await inMenu("Codex");
    expect(shown()).toContain("Codex could not start");
    expect(shown()).toContain("The screen could not be opened");
    expect(has("Try again")).toBe(true);
    await click("Back to Claude");
    await vi.waitFor(() => expect(store().claudeSessions.s1?.agent).toBe("claude"));
    await settle();
    expect(box()?.getAttribute("aria-label")).toBe("Message Claude");
    expect(shown()).toContain("hi there");
  });

  it("says that the other one has ended, above the message box", async () => {
    holder = "codex";
    live = { ...live, agent: "codex" };
    await show();
    await act(async () => store().endClaudeSession("s1", { kind: "exited", code: 3 }));
    await settle();
    expect(shown()).toContain("Codex has endedExit code 3");
    expect(has("Try again")).toBe(true);
    expect(has("Back to Claude")).toBe(true);
  });
});

describe("another agent that ends before it takes a message", () => {
  const lines = "error: unknown setting `modle`\n  in ~/.codex/config.toml";
  const ends = async () => {
    await act(async () => store().endClaudeSession("s1", { kind: "exited", code: 1 }));
    await act(async () =>
      store().applyClaudeSessionChanged({ ...live, state: "exited", last_lines: lines }),
    );
    await settle();
  };

  it("says in its own words why, where the chat would be", async () => {
    holder = "codex";
    live = { ...live, agent: "codex" };
    chat = { ...chat, started: false, entries: [] };
    await show();
    await ends();
    expect(shown()).toContain("Codex could not start");
    expect(document.querySelector("pre")?.textContent).toBe(lines);
    expect(shown()).not.toContain("Restart");
    expect(has("Try again")).toBe(true);
    expect(has("Back to Claude")).toBe(true);
  });

  it("does so above the message box, which says what helps", async () => {
    holder = "codex";
    live = { ...live, agent: "codex" };
    await show();
    await ends();
    expect(shown()).toContain("Codex could not start");
    expect(document.querySelector("pre")?.textContent).toBe(lines);
    expect(document.body.innerHTML).not.toContain("Restart to continue");
    expect(document.body.innerHTML).toContain("Try again, or go back to Claude.");
  });

  it("keeps the words when the exit code comes after them, and only for that run", async () => {
    store().applyClaudeSessionChanged(live);
    store().applyClaudeSessionChanged({ ...live, state: "exited", last_lines: lines });
    store().endClaudeSession("s1", { kind: "exited", code: 1 });
    expect(store().claudeSessionEnds.s1).toEqual({ kind: "exited", code: 1, lastLines: lines });
    store().applyClaudeSessionChanged({ ...live, pty_id: live.pty_id + 1 });
    store().endClaudeSession("s1", { kind: "exited", code: 1 });
    expect(store().claudeSessionEnds.s1).toEqual({ kind: "exited", code: 1 });
  });

  it("does so under the terminal", async () => {
    holder = "codex";
    live = { ...live, agent: "codex" };
    useAppStore.setState({ claudeDefaultView: "terminal" });
    await show();
    await ends();
    const strip = [...document.querySelectorAll('[role="status"]')].at(-1);
    expect(strip?.textContent).toContain("Codex could not start");
    expect(strip?.querySelector("pre")?.textContent).toBe(lines);
  });

  it("fits its buttons when there is nothing to say", async () => {
    holder = "codex";
    live = { ...live, agent: "codex" };
    chat = { ...chat, started: false, entries: [] };
    await show();
    await act(async () => store().endClaudeSession("s1", { kind: "exited", code: 0 }));
    await settle();
    expect(shown()).toContain("Codex has ended");
    expect(shown()).toContain("Try again, or go back to Claude.");
  });
});

describe("the strip under the terminal", () => {
  it("says that the other one has ended, with the way back", async () => {
    holder = "codex";
    live = { ...live, agent: "codex" };
    useAppStore.setState({ claudeDefaultView: "terminal" });
    await show();
    await act(async () => store().endClaudeSession("s1", { kind: "exited", code: 3 }));
    await settle();
    expect(shown()).toContain("Codex has ended. Exit code 3");
    expect(has("Try again")).toBe(true);
    await click("Back to Claude");
    expect(holder).toBe("claude");
  });

  it("reads as before when it was Claude", async () => {
    useAppStore.setState({ claudeDefaultView: "terminal" });
    await show();
    await act(async () => store().endClaudeSession("s1", { kind: "exited", code: 3 }));
    await settle();
    expect(shown()).toContain("Claude stopped with code 3");
    expect(has("Restart")).toBe(true);
    expect(has("Back to Claude")).toBe(false);
  });
});

/** Something that takes as long as the test wants. */
function gate(): [Promise<void>, () => Promise<void>] {
  let open = () => {};
  const waits = new Promise<void>((done) => (open = done));
  return [waits, () => act(async () => open())];
}
const type = async (words: string) => {
  await act(async () => {
    const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!;
    set.call(box(), words);
    box()!.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => {
    box()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  });
  await settle();
};

describe("while the old agent takes its time to end", () => {
  it("delivers what was sent meanwhile, also when the person has left the session", async () => {
    const [ends, end] = gate();
    untilEnd = ends;
    await show();
    await inMenu("Codex");
    await type("for Codex");
    expect(calls("send_chat_message")).toEqual([]);
    await cleanupUi();
    await end();
    await vi.waitFor(() => expect(calls("send_chat_message")).toHaveLength(1));
    await settle();
    expect(calls("send_chat_message")).toEqual([
      expect.objectContaining({ sessionId: "s1", content: "for Codex" }),
    ]);
  });

  it("lets a command wait, too", async () => {
    holder = "codex";
    live = { ...live, agent: "codex" };
    const [ends, end] = gate();
    untilEnd = ends;
    await show();
    await inMenu("Claude");
    await type("/compact");
    expect(calls("send_chat_message")).toEqual([]);
    await end();
    await vi.waitFor(() => expect(calls("send_chat_message")).toHaveLength(1));
  });

  it("doesn't show its question again, and no message becomes the answer", async () => {
    const [ends, end] = gate();
    untilEnd = ends;
    busy = "asking";
    await show();
    await change({ waiting: { reason: "question", detail: "Which database?", since_ms: 1 } });
    await tell({ ask: question() });
    expect(shown()).toContain("Which database?");
    await inMenu("Codex");
    await click("Stop and switch");
    expect(shown()).toContain("Handing over to Codex");
    // The header still tells what the old one does, until it is gone.
    const below = () => box()!.closest("[class*=view]")?.textContent;
    expect(below()).toContain("Handing over to Codex");
    expect(below()).not.toContain("Which database?");
    expect(box()?.getAttribute("aria-label")).toMatch(/^Message /);
    await type("for Codex");
    // Still the old page of the conversation, until the new one comes.
    await end();
    expect(shown()).not.toContain("Which database?");
    await vi.waitFor(() => expect(calls("send_chat_message")).toHaveLength(1));
    expect(calls("answer_claude_ask")).toEqual([]);
    expect(calls("give_claude_answer")).toEqual([]);
  });

  it("shows what the new one asks at its start", async () => {
    await show();
    const reallyDo = host.invoke.getMockImplementation()!;
    host.invoke.mockImplementation(async (command, args) => {
      const reply = await reallyDo(command, args);
      if (command === "open_claude_session" && holder === "codex") {
        chat = { ...chat, started: false };
        live = { ...live, waiting: { reason: "question", detail: "Sign in with ChatGPT", since_ms: 1 } };
        return { session: live, reused: false };
      }
      return reply;
    });
    await inMenu("Codex");
    await vi.waitFor(() => expect(shown()).toContain("Sign in with ChatGPT"), { timeout: 3000 });
    expect(store().sessionHandOvers).toEqual({ s1: "codex" });
    expect(shown()).not.toContain("Handing over");
  });

  it.each(["chat", "terminal"] as const)("never says that a start has failed: %s", async (view) => {
    const [switched, done] = gate();
    untilSwitched = switched;
    chat = { ...chat, started: false, entries: [] };
    await show();
    await inMenu("Codex");
    if (view === "terminal") {
      await act(async () => store().updateClaudeView("s1", (v) => ({ ...v, chosen: "terminal" })));
      await settle();
    }
    expect(store().claudeSessionEnds.s1).toBeDefined();
    expect(shown()).toContain("Handing over to Codex");
    expect(shown()).not.toMatch(/Session ended|could not start|has ended|Restart/);
    await done();
  });
});

describe("a usage limit", () => {
  it("offers the others, first one first, and can be put away", async () => {
    await show();
    const until_ms = new Date().setHours(23, 59, 0, 0);
    await tell({ limit: { until_ms } });
    expect(shown()).toContain("Claude's usage limit is reached");
    expect(shown()).toContain(`Resets at ${formatTime(until_ms, "en")}`);
    expect(button("Use Codex").dataset.variant).toBe("primary");
    expect(button("Use Antigravity").dataset.variant).toBe("secondary");
    await click("Dismiss");
    expect(shown()).not.toContain("usage limit");
    // The next one is news again.
    await tell({ limit: { until_ms: until_ms + 48 * HOUR } });
    expect(shown()).toMatch(/Resets \w+day at /);
  });

  it("offers again at the next limit when none of them says until when", async () => {
    await show();
    await tell({ limit: {} });
    await click("Dismiss");
    expect(shown()).not.toContain("usage limit");
    await tell({ limit: undefined });
    await tell({ limit: {} });
    expect(shown()).toContain("Claude's usage limit is reached");
  });

  it("stays closed for the same limit when the person comes back", async () => {
    await show();
    await tell({ limit: {} });
    await click("Dismiss");
    await cleanupUi();
    useAppStore.setState({ claudeChats: {} });
    await show();
    expect(shown()).toContain("hi there");
    expect(shown()).not.toContain("usage limit");
  });

  it("does not switch by itself", async () => {
    await show();
    await tell({ limit: { until_ms: Date.now() + HOUR } });
    expect(calls("switch_session_agent")).toEqual([]);
    await click("Use Codex");
    expect(calls("switch_session_agent")).toEqual([
      { chatSessionId: "s1", agent: "codex", stopWork: false },
    ]);
  });

  it("names the model when only that one is at its limit", async () => {
    await show();
    await tell({ model: "claude-opus-5-5", limit: { one_model: true } });
    expect(shown()).toContain("The usage limit for Opus 5.5 is reached");
    expect(shown()).toContain("You can still choose another model.");
  });

  it("says nothing when nobody else is there", async () => {
    known = { codex: { installed: false }, antigravity: { installed: false } };
    await show();
    await tell({ limit: { until_ms: Date.now() + HOUR } });
    expect(shown()).not.toContain("usage limit");
  });

  it("leads back to Claude once its limit is over", async () => {
    holder = "codex";
    live = { ...live, agent: "codex" };
    backMs = Date.now() - 1000;
    await show();
    expect(shown()).toContain("Claude's usage limit has reset");
    expect(button("Back to Claude").dataset.variant).toBe("secondary");
    await click("Back to Claude");
    expect(holder).toBe("claude");
  });
});

describe("a session of another machine", () => {
  it("shows who has it, and offers nothing", async () => {
    live = { ...live, agent: "codex" };
    useAppStore.setState({
      workspaces: [{ ...makeWorkspace("w1"), remote_connection_id: "far" }],
      claudeSessions: { s1: { ...live, connectionId: "far" } },
      sessionHolders: { s1: "codex" },
      claudeChats: {},
    });
    await show(true);
    await tell({ limit: { until_ms: Date.now() + HOUR } });
    expect(calls("get_session_agents")).toEqual([]);
    expect(document.querySelector("section")?.getAttribute("aria-label")).toBe("Codex session");
    expect(has("Back to Claude")).toBe(false);
    expect(shown()).not.toContain("usage limit");
  });
});
