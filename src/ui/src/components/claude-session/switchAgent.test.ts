// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { selectSessionAgent } from "../../stores/slices/sessionAgentsSlice";
import { useAppStore } from "../../stores/useAppStore";
import type { SessionAgents } from "../../types/claudeSession";
import { EMPTY_CHAT } from "../claude-chat/chatState";
import { switchAgent, untilHandedOver } from "./switchAgent";
import { makeEntry } from "./testing";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));

const store = () => useAppStore.getState();
const holder = () => selectSessionAgent("s1")(store());
const agentsWith = (current: string): SessionAgents => ({
  agents: (["claude", "codex", "antigravity"] as const).map((agent) => ({
    agent,
    is_current: agent === current,
    installed: true,
    blocked: null,
    limited: false,
    limited_until_ms: null,
  })),
  claude_is_back_ms: null,
});
const live = (agent: "claude" | "codex", over = {}) =>
  makeEntry({ chat_session_id: "s1", workspace_id: "w1", agent, ...over });
const chat = (over = {}) => ({ ...EMPTY_CHAT, status: "ready" as const, started: true, ...over });
const codexGuide = {
  tool: "codex",
  display_name: "Codex CLI",
  purpose: "",
  platform: "linux",
  install_options: [],
};

/** What the host does with `switch_session_agent`. */
let onSwitch: (args: Record<string, unknown>) => void;

beforeEach(() => {
  vi.useRealTimers();
  onSwitch = () => store().endClaudeSession("s1", { kind: "exited", code: 0 });
  host.invoke.mockReset();
  host.invoke.mockImplementation(async (command, args = {}) => {
    if (command === "switch_session_agent") onSwitch(args);
    if (command === "get_session_agents") return agentsWith(holder());
    return undefined;
  });
  useAppStore.setState({
    claudeSessions: { s1: live("claude") },
    claudeSessionEnds: {},
    claudeSessionLastExit: {},
    claudeChats: { s1: chat() },
    claudePendingPrompts: {},
    claudeRestarting: {},
    sessionAgents: {},
    sessionHolders: {},
    sessionSwitchAsked: {},
    sessionHandOvers: {},
    chatDrafts: { s1: "half a thought" },
    lastMissingCli: null,
    activeModal: null,
    missingCliDismissedTools: [],
    toasts: [],
  });
});

const switches = () => host.invoke.mock.calls.filter(([name]) => name === "switch_session_agent");

describe("handing a session to another agent", () => {
  it("ends the old one and leaves the session open for the new one", async () => {
    let duringSwitch = {};
    const end = onSwitch;
    onSwitch = (args) => {
      duringSwitch = store().claudeRestarting;
      end(args);
    };
    await switchAgent("s1", "codex");
    expect(switches()).toEqual([
      ["switch_session_agent", { chatSessionId: "s1", agent: "codex", stopWork: false }],
    ]);
    expect(duringSwitch).toEqual({ s1: true });
    expect(store().claudeRestarting.s1).toBe(false);
    expect(store().claudeSessionEnds).toEqual({});
    expect(holder()).toBe("codex");
    // The draft is the person's, the conversation stays.
    expect(store().chatDrafts.s1).toBe("half a thought");
    expect(store().claudeChats.s1.status).toBe("ready");
  });

  it("says that it hands over until the new one has started", async () => {
    await switchAgent("s1", "codex");
    expect(store().sessionHandOvers).toEqual({ s1: "codex" });
    useAppStore.setState({ claudeChats: { s1: chat({ started: false }) } });
    useAppStore.setState({ claudeSessions: { s1: live("codex") } });
    await Promise.resolve();
    expect(store().sessionHandOvers).toEqual({ s1: "codex" });
    useAppStore.setState({ claudeChats: { s1: chat() } });
    await vi.waitFor(() => expect(store().sessionHandOvers).toEqual({}));
  });

  it("stops saying so when the new one can't start", async () => {
    await switchAgent("s1", "codex");
    store().endClaudeSession("s1", { kind: "error", message: "no screen" });
    await vi.waitFor(() => expect(store().sessionHandOvers).toEqual({}));
    expect(store().claudeSessionEnds.s1).toEqual({ kind: "error", message: "no screen" });
    expect(holder()).toBe("codex");
  });

  it("asks first when something would be lost, and stops it only then", async () => {
    onSwitch = () => {
      throw "AGENT_IS_BUSY:background";
    };
    await switchAgent("s1", "codex");
    expect(store().sessionSwitchAsked).toEqual({ s1: { to: "codex", busy: "background" } });
    expect(store().sessionHandOvers).toEqual({});
    expect(store().claudeRestarting.s1).toBe(false);
    expect(holder()).toBe("claude");
    expect(store().toasts).toEqual([]);

    onSwitch = () => store().endClaudeSession("s1", { kind: "exited", code: 0 });
    await switchAgent("s1", "codex", true);
    expect(switches().at(-1)?.[1]).toMatchObject({ stopWork: true });
    expect(store().sessionSwitchAsked).toEqual({});
    expect(holder()).toBe("codex");
  });

  it("shows how to install a missing program, also when that was put away before", async () => {
    onSwitch = () => {
      store().reportMissingCli(codexGuide);
      throw "Codex CLI is not installed.";
    };
    useAppStore.setState({ missingCliDismissedTools: ["codex"] });
    await switchAgent("s1", "codex");
    expect(store().activeModal).toBe("missingCli");
    expect(holder()).toBe("claude");
    expect(store().claudeSessions.s1).toBeDefined();
    expect(store().claudeSessionEnds).toEqual({});
  });

  it("says so in words when nobody told how to install it", async () => {
    vi.useFakeTimers();
    onSwitch = () => {
      throw "MISSING_CLI:codex";
    };
    // Of another program.
    useAppStore.setState({ lastMissingCli: { ...codexGuide, tool: "gh" } });
    const done = switchAgent("s1", "codex");
    await vi.advanceTimersByTimeAsync(1100);
    await done;
    expect(store().activeModal).toBeNull();
    expect(store().toasts.map((toast) => toast.message)).toEqual(["Codex is not installed"]);
  });

  it.each([
    ["AGENT_NEEDS_TRUSTED_CODE", "Couldn't switch to Codex: Allow the fork's code first"],
    ["the disk is full", "Couldn't switch to Codex: the disk is full"],
  ])("tells why it failed: %s", async (error, told) => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    onSwitch = () => {
      throw error;
    };
    await switchAgent("s1", "codex");
    expect(store().toasts.map((toast) => toast.message)).toEqual([told]);
    expect(store().sessionHandOvers).toEqual({});
    expect(holder()).toBe("claude");
  });

  it("gives back what the old one has not read, in front of the draft", async () => {
    useAppStore.setState({
      claudeChats: {
        s1: chat({
          queued: [
            { text: "first", from: null },
            { text: "from a session", from: "Lead 2" },
          ],
        }),
      },
      claudePendingPrompts: {
        s1: [
          { id: "1", text: "first", after: null },
          // Comes back by itself when it can't be sent.
          { id: "2", text: "on its way", after: null, sending: true },
        ],
      },
    });
    await switchAgent("s1", "codex", true);
    expect(store().chatDrafts.s1).toBe("first\n\nhalf a thought");
    expect(store().claudePendingPrompts.s1.map(({ id }) => id)).toEqual(["2"]);
    expect(store().claudeNotSent.s1 ?? false).toBe(false);
  });

  it("does nothing when it has the session already, or while it restarts", async () => {
    await switchAgent("s1", "claude");
    useAppStore.setState({ claudeRestarting: { s1: true } });
    await switchAgent("s1", "codex");
    expect(switches()).toEqual([]);
  });

  it("goes back to Claude from one that ended", async () => {
    useAppStore.setState({
      claudeSessions: {},
      sessionHolders: { s1: "codex" },
      claudeSessionEnds: { s1: { kind: "error", message: "no" } },
    });
    onSwitch = () => {};
    await switchAgent("s1", "claude");
    expect(holder()).toBe("claude");
    expect(store().claudeSessionEnds).toEqual({});
  });
});

describe("a message sent meanwhile", () => {
  it("waits until the old one has ended, and leaves the start to the host", async () => {
    await untilHandedOver("s1");
    useAppStore.setState({
      claudeSessions: {},
      sessionHandOvers: { s1: "codex" },
      claudeRestarting: { s1: true },
    });
    let sent = false;
    const waits = untilHandedOver("s1").then(() => (sent = true));
    await Promise.resolve();
    expect(sent).toBe(false);
    store().setClaudeRestarting("s1", false);
    await waits;
    expect(sent).toBe(true);
    expect(store().claudeSessions).toEqual({});
  });
});
