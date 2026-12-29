// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import { makeEntry } from "../claude-session/testing";
import { EMPTY_CHAT } from "./chatState";
import { ClaudeChatView } from "./ClaudeChatView";
import { asQuote } from "./messageText";
import { prompt, text, tool } from "./testing";

const calls = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
  run: vi.fn<(sessionId: string, command: string) => Promise<void>>(),
  dialog: vi.fn<(options: { directory?: boolean }) => Promise<string | string[] | null>>(),
  copied: vi.fn<(text: string) => Promise<void>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: calls.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: calls.dialog }));
vi.mock("@tauri-apps/plugin-clipboard-manager", async (original) => ({
  ...(await original<typeof import("@tauri-apps/plugin-clipboard-manager")>()),
  writeText: calls.copied,
}));
vi.mock("../claude-session/runInClaude", async (original) => ({
  ...(await original<typeof import("../claude-session/runInClaude")>()),
  runInClaude: calls.run,
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let box: HTMLElement;
let root: Root;

const said = "Use **sessions**:\n\n- one per tab";
const talk: ClaudeChatEntry[] = [
  prompt("p1", "Which login do we keep?\nAnd why?"),
  text("a1", said),
  tool("t1", "Bash", { command: "ls" }),
  text("a2", "Done."),
];

function show(more: { isRemote?: boolean; entries?: ClaudeChatEntry[] } = {}) {
  act(() =>
    root.render(
      <ClaudeChatView
        sessionId="a"
        workspaceId="w1"
        isRemote={more.isRemote ?? false}
        chat={{ ...EMPTY_CHAT, status: "ready", started: true, entries: more.entries ?? talk }}
        onScreen
        ready
        working={false}
        onReload={() => {}}
        onSend={async () => {}}
        onSendFailed={() => {}}
        onStop={() => {}}
        onOpenTerminal={() => {}}
      />,
    ),
  );
}
const input = () => box.querySelector<HTMLTextAreaElement>("[data-chat-input]")!;
const rows = () => [...document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')];
const labels = () => rows().map((row) => row.textContent);
const choose = (label: string) =>
  act(async () => rows().find((row) => row.textContent?.startsWith(label))!.click());
const openPlus = () =>
  act(async () => box.querySelector<HTMLElement>('[aria-label="Add files, folders and more"]')!.click());
const rightClick = (element: Element) =>
  act(async () => {
    element.dispatchEvent(
      new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 9, clientY: 9 }),
    );
  });
const session = (over: Parameters<typeof makeEntry>[0] = {}) =>
  useAppStore.setState({
    claudeSessions: { a: makeEntry({ chat_session_id: "a", state: "idle", waiting: null, ...over }) },
  });

beforeEach(() => {
  calls.invoke.mockReset().mockResolvedValue([]);
  calls.run.mockReset().mockResolvedValue();
  calls.dialog.mockReset().mockResolvedValue(null);
  calls.copied.mockReset().mockResolvedValue();
  useAppStore.setState({ chatDrafts: {}, claudePlaces: {}, claudeChats: {}, claudeSessionEnds: {} });
  session();
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
});

describe("the + menu", () => {
  it("has files, folder, commands, connectors, skills and plugins", async () => {
    show();
    await openPlus();
    expect(labels()).toEqual([
      "Add files or photosCtrl+U",
      "Add folder",
      "Slash commands",
      "Connectors",
      "Skills",
      "Plugins",
    ]);
    await choose("Plugins");
    expect(calls.run).toHaveBeenCalledWith("a", "/plugin");
    expect(rows()).toEqual([]);
  });

  it("gives a chosen folder to Claude Code, and nothing without one", async () => {
    show();
    await openPlus();
    await choose("Add folder");
    expect(calls.run).not.toHaveBeenCalled();
    calls.dialog.mockResolvedValue("C:\\work\\my docs");
    await openPlus();
    await choose("Add folder");
    expect(calls.run).toHaveBeenCalledWith("a", "/add-dir C:\\work\\my docs");
  });

  it("offers no folder of this machine to a session on another one", async () => {
    show({ isRemote: true });
    await openPlus();
    expect(labels()).not.toContain("Add folder");
  });

  describe("permission mode", () => {
    const withMode = (permission_mode?: string | null) =>
      useAppStore.setState({ claudeChats: { a: { ...EMPTY_CHAT, permission_mode } } });
    const entry = () => rows().find((row) => row.textContent?.startsWith("Permission mode"));
    const modes = () =>
      [...document.querySelectorAll<HTMLButtonElement>('[role="menuitemcheckbox"]')].map(
        (row) => `${row.textContent}${row.getAttribute("aria-checked") === "true" ? " *" : ""}`,
      );
    const pick = (label: string) =>
      act(async () =>
        [...document.querySelectorAll<HTMLButtonElement>('[role="menuitemcheckbox"]')]
          .find((row) => row.textContent === label)!
          .click(),
      );
    const open = async () => {
      show();
      await openPlus();
      await act(async () => entry()!.click());
    };

    it("shows the one that is on, and sets another", async () => {
      withMode("auto");
      await open();
      expect(entry()?.textContent).toBe("Permission modeAuto");
      expect(modes()).toEqual(["Auto *", "Manual", "Accept edits", "Plan"]);
      await pick("Accept edits");
      expect(calls.invoke).toHaveBeenCalledWith("set_claude_permission_mode", {
        chatSessionId: "a",
        mode: "acceptEdits",
      });
    });

    it("offers bypass only to a session that was started with it", async () => {
      withMode("plan");
      session({ permission_mode: "bypass" });
      await open();
      expect(modes()).toEqual(["Auto", "Manual", "Accept edits", "Plan *", "Bypass permissions"]);
    });

    const underTheBox = () =>
      document.querySelector<HTMLButtonElement>('button[title="Permission mode"]');

    it("stands under the box only when it isn't the one the session was started with", async () => {
      session({ permission_mode: "bypass" });
      withMode("bypassPermissions");
      show();
      expect(underTheBox()).toBeNull();
      await act(async () => withMode("plan"));
      expect(underTheBox()?.textContent).toBe("Plan");
      await act(async () => underTheBox()!.click());
      await pick("Bypass permissions");
      expect(calls.invoke).toHaveBeenCalledWith("set_claude_permission_mode", {
        chatSessionId: "a",
        mode: "bypassPermissions",
      });
    });

    it.each([
      ["MODE_NOT_AVAILABLE", "Claude doesn't offer this mode here."],
      ["Claude is waiting for an answer in its terminal", "asking something in its terminal"],
      ["MODE_UNKNOWN", "The permission mode wasn't changed."],
    ])("says why it stayed: %s", async (reason, words) => {
      withMode("default");
      useAppStore.setState({ toasts: [] });
      vi.spyOn(console, "error").mockImplementation(() => {});
      calls.invoke.mockImplementation(async (command) => {
        if (command === "set_claude_permission_mode") throw reason;
        return [];
      });
      await open();
      await pick("Plan");
      expect(useAppStore.getState().toasts.at(-1)?.message).toContain(words);
    });

    it("is missing for an older machine, and off while Claude works", async () => {
      withMode();
      show();
      await openPlus();
      expect(entry()).toBeUndefined();
      withMode("auto");
      act(() => session({ state: "running" }));
      expect(entry()?.disabled).toBe(true);
      expect(entry()?.title).toBe("Possible once Claude is done.");
    });
  });

  it("says why Claude can't take a command while it works", async () => {
    session({ state: "running" });
    show();
    await openPlus();
    const plugins = rows().find((row) => row.textContent === "Plugins")!;
    expect(plugins.disabled).toBe(true);
    expect(plugins.title).toBe("Possible once Claude is done.");
    expect(rows()[0].disabled).toBe(false);
  });

  it("shows the servers and skills in the app, also while it works", async () => {
    session({ state: "running" });
    show();
    for (const [name, modal] of [
      ["Connectors", "sessionServers"],
      ["Skills", "sessionSkills"],
    ]) {
      await openPlus();
      await choose(name);
      expect(useAppStore.getState().activeModal).toBe(modal);
      expect(useAppStore.getState().modalData).toMatchObject({ sessionId: "a" });
    }
    expect(calls.run).not.toHaveBeenCalled();
  });

  it("puts / into an empty box and never touches a draft", async () => {
    show();
    await openPlus();
    await choose("Slash commands");
    expect(input().value).toBe("/");
    await openPlus();
    expect(rows().find((row) => row.textContent === "Slash commands")!.disabled).toBe(true);
  });

  it("opens the file dialog with Ctrl+U", async () => {
    show();
    const key = new KeyboardEvent("keydown", { key: "u", ctrlKey: true, bubbles: true, cancelable: true });
    await act(async () => {
      input().dispatchEvent(key);
    });
    expect(key.defaultPrevented).toBe(true);
    expect(calls.dialog).toHaveBeenCalledWith({ multiple: true });
  });
});

describe("the menu of a message", () => {
  const mine = () => box.querySelector("[data-prompt]")!;
  const claudes = () => box.querySelector("[data-said]")!;

  it("copies, quotes and rewinds what a person sent", async () => {
    show();
    await rightClick(mine());
    expect(labels()).toEqual([
      "Copy message",
      "Quote in message",
      "Rewind…Opens Claude Code's own rewind",
      "ForkA new session that goes on from this conversation",
    ]);
    await choose("Copy message");
    expect(calls.copied).toHaveBeenCalledWith("Which login do we keep?\nAnd why?");
    await rightClick(mine());
    await choose("Rewind");
    expect(calls.run).toHaveBeenCalledWith("a", "/rewind");
  });

  it("copies what Claude said as it reads, or as Markdown, all of the turn", async () => {
    show();
    await rightClick(claudes());
    expect(labels()).toEqual([
      "Copy message",
      "Copy message as Markdown",
      "Quote in message",
      "ForkA new session that goes on from this conversation",
    ]);
    await choose("Copy message as Markdown");
    expect(calls.copied).toHaveBeenLastCalledWith(`${said}\n\nDone.`);
    await rightClick(claudes());
    await rows()[0].click();
    await act(async () => {});
    const plain = calls.copied.mock.lastCall![0];
    expect(plain).toContain("Use sessions:");
    expect(plain).toContain("Done.");
    expect(plain).not.toContain("ls");
  });

  it("puts the quote behind what is already written", async () => {
    useAppStore.setState({ chatDrafts: { a: "See this" } });
    show();
    await rightClick(mine());
    await choose("Quote in message");
    expect(input().value).toBe("See this\n\n> Which login do we keep?\n> And why?\n\n");
  });

  it("doesn't rewind while Claude works, and says so", async () => {
    session({ state: "running" });
    show();
    await rightClick(mine());
    const rewind = rows().find((row) => row.textContent?.startsWith("Rewind"))!;
    expect(rewind.disabled).toBe(true);
    expect(rewind.textContent).toContain("Possible once Claude is done.");
  });

  it("opens by the … of a message too", async () => {
    show();
    const more = box.querySelector<HTMLElement>('[data-prompt] [aria-label="Message actions"]')!;
    await act(async () => more.click());
    expect(labels()[0]).toBe("Copy message");
  });

  it("forks on the machine that runs Claude, and opens the fork", async () => {
    const fork = { id: "f1", workspace_id: "w1", name: "Login (fork)", status: "Active" };
    calls.invoke.mockImplementation(async (command) => (command === "fork_claude_session" ? fork : []));
    show();
    await rightClick(claudes());
    await choose("Fork");
    expect(calls.invoke).toHaveBeenCalledWith("fork_claude_session", { chatSessionId: "a" });
    const { sessionsByWorkspace, selectedSessionIdByWorkspaceId } = useAppStore.getState();
    expect(sessionsByWorkspace.w1).toContainEqual(fork);
    expect(selectedSessionIdByWorkspaceId.w1).toBe("f1");
  });

  it("says in words that there is nothing to fork yet", async () => {
    const addToast = vi.fn();
    useAppStore.setState({ addToast });
    vi.spyOn(console, "error").mockImplementationOnce(() => {});
    calls.invoke.mockImplementation(async (command) => {
      if (command === "fork_claude_session") throw "NOTHING_TO_FORK";
      return [];
    });
    show();
    await rightClick(claudes());
    await choose("Fork");
    expect(addToast).toHaveBeenCalledWith("Nothing to fork yet. Send Claude a message first.");
  });

  it("offers no fork of another machine's session", async () => {
    show({ isRemote: true });
    await rightClick(claudes());
    expect(labels()).toEqual(["Copy message", "Copy message as Markdown", "Quote in message"]);
  });

  it("leaves the rest of the view to itself", async () => {
    show();
    await rightClick(box.querySelector('[role="log"]')!);
    expect(rows()).toEqual([]);
  });
});

it("quotes empty lines too", () => {
  expect(asQuote("a\r\n\nb\n")).toBe("> a\n>\n> b\n\n");
});
