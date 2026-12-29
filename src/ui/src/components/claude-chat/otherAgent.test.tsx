// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import type { SessionAgent } from "../../types/claudeSession";
import { makeEntry } from "../claude-session/testing";
import { cleanupUi, renderUi } from "../ui/test-render";
import { EMPTY_CHAT } from "./chatState";
import { ClaudeChatView } from "./ClaudeChatView";
import { note, prompt, text } from "./testing";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }),
}));

const talk: ClaudeChatEntry[] = [
  prompt("p1", "Which login do we keep?"),
  text("a1", "The old one."),
  note("n1", { note: "agent", text: "codex" }),
  prompt("p2", "Then remove the other"),
  text("a2", "Done."),
];
const onSend = vi.fn(async () => {});
const box = () => document.querySelector<HTMLTextAreaElement>("[data-chat-input]")!;
const rows = () =>
  [...document.querySelectorAll('[role="menuitem"]')].map((row) => row.textContent ?? "");

async function show(agent: SessionAgent, entries = talk) {
  useAppStore.setState({
    claudeSessions: {
      a: makeEntry({ chat_session_id: "a", state: "idle", waiting: null, agent }),
    },
  });
  return renderUi(
    <ClaudeChatView
      sessionId="a"
      workspaceId="w1"
      isRemote={false}
      chat={{ ...EMPTY_CHAT, status: "ready", started: true, entries }}
      onScreen
      ready
      working={false}
      onReload={() => {}}
      onSend={onSend}
      onSendFailed={() => {}}
      onStop={() => {}}
      onOpenTerminal={() => {}}
    />,
  );
}
const openPlus = () =>
  act(async () =>
    document.querySelector<HTMLElement>('[aria-label="Add files, folders and more"]')!.click(),
  );
const rightClick = (words: string) =>
  act(async () => {
    const element = [...document.querySelectorAll("p")].find((p) => p.textContent === words)!;
    element.dispatchEvent(
      new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 9, clientY: 9 }),
    );
  });
const type = (value: string) =>
  act(async () => {
    const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!;
    set.call(box(), value);
    box().setSelectionRange(value.length, value.length);
    box().dispatchEvent(new Event("input", { bubbles: true }));
  });

beforeEach(() => {
  onSend.mockClear();
  host.invoke.mockReset().mockImplementation(async (command) =>
    command === "get_session_agents"
      ? null
      : command === "list_slash_commands"
        ? [{ name: "compact", description: "Make room", source: "builtin" }]
        : [],
  );
  useAppStore.setState({
    chatDrafts: {},
    claudePlaces: {},
    claudeChats: {},
    claudeSessionEnds: {},
    sessionAgents: {},
    sessionHolders: {},
  });
});
afterEach(async () => {
  await cleanupUi();
  await i18n.changeLanguage("en");
});

describe("while another agent holds the session", () => {
  it("asks for a message to that one, and shows who went on from where", async () => {
    await show("codex");
    expect(box().getAttribute("aria-label")).toBe("Message Codex");
    expect(document.body.textContent).toContain("Codex continues from here");
  });

  it("adds files, and none of Claude Code's commands", async () => {
    await show("codex");
    await openPlus();
    expect(rows()).toEqual(["Add files or photosCtrl+U", "Connectors", "Skills"]);
  });

  it("offers none of Claude Code's commands", async () => {
    await show("codex");
    await type("/");
    expect(document.querySelector('[role="listbox"]')).toBeNull();
    await cleanupUi();
    await show("claude");
    await type("/");
    expect(document.querySelector('[role="listbox"]')).not.toBeNull();
  });

  describe("the skills of Codex", () => {
    const skill = (name: string) => ({
      name,
      description: `About ${name}`,
      source: "codex",
      group: "skill",
    });
    const asked = () =>
      host.invoke.mock.calls.filter(([command]) => command === "list_slash_commands").length;
    const offered = () =>
      [...document.querySelectorAll('[role="option"]')].map((option) => option.textContent);
    const press = (key: string) =>
      act(async () => {
        box().dispatchEvent(
          new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }),
        );
      });

    beforeEach(() => {
      host.invoke.mockImplementation(async (command) =>
        command === "get_session_agents"
          ? null
          : command === "list_slash_commands"
            ? [skill("draw"), skill("review-api")]
            : [],
      );
    });

    it.each(["$", "/"])("are listed after %s", async (sign) => {
      await show("codex");
      // Codex has to be started for them.
      expect(asked()).toBe(0);
      await type(sign);
      expect(offered()).toEqual(["draw", "review-api"]);
      await type(`${sign}dr`);
      expect(offered()).toEqual(["draw"]);
      expect(asked()).toBe(1);
    });

    it("go into the message the way Codex runs them", async () => {
      await show("codex");
      await type("/dr");
      await press("Enter");
      expect(box().value).toBe("$draw ");
      expect(onSend).not.toHaveBeenCalled();
      await type("$draw a cat");
      await press("Enter");
      expect(onSend).toHaveBeenCalledWith("$draw a cat", expect.anything());
    });

    it("don't get in the way of a price", async () => {
      await show("codex");
      await type("$ 5 is too much");
      expect(offered()).toEqual([]);
      await press("Enter");
      expect(onSend).toHaveBeenCalledWith("$ 5 is too much", expect.anything());
    });

    it("stay out of a session of Antigravity", async () => {
      await show("antigravity");
      await type("/");
      expect(offered()).toEqual([]);
      expect(asked()).toBe(0);
    });
  });

  it("can't go back to an earlier message", async () => {
    await show("claude");
    await rightClick("Then remove the other");
    const forClaude = rows();
    expect(forClaude.some((row) => /rewind|go back/i.test(row))).toBe(true);
    await cleanupUi();
    await show("codex");
    await rightClick("Then remove the other");
    expect(rows().length).toBeGreaterThan(0);
    expect(rows().some((row) => /rewind|go back/i.test(row))).toBe(false);
  });
});

describe("the names in other languages", () => {
  it.each([
    ["de", "claude", "Claudes"],
    ["de", "codex", "Codex’"],
    ["fr", "claude", "de Claude"],
    ["fr", "antigravity", "d’Antigravity"],
    ["ja", "codex", "Codex"],
  ])("%s: %s", (language, agent, words) => {
    const name = { claude: "Claude", codex: "Codex", antigravity: "Antigravity" }[agent];
    expect(i18n.services.interpolator.interpolate("{{agent, of}}", { agent: name }, language, {})).toBe(words);
  });

  it("mean Claude where nobody says who", () => {
    expect(i18n.t("chat:claude_error_title")).toBe("Claude could not start");
    expect(i18n.t("chat:claude_error_title", { agent: "Codex" })).toBe("Codex could not start");
  });
});
