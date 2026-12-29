// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { LiveClaudeSession } from "../../types/claudeSession";
import { formatTime } from "../scheduler/calendarFormat";
import { page } from "../claude-chat/testing";
import { ClaudeSessionPane } from "./ClaudeSessionPane";
import { makeEntry } from "./testing";
import { RowMenu } from "../sessions/RowMenu";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import type { ClaudeChatPage, ClaudeStartQuestion } from "../../types/claudeChat";
import type { ChatSession } from "../../types/chat";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
  ask: vi.fn(() => Promise.resolve(true)),
  /** What a person types into the terminal. */
  type: (_: string) => {},
  screen: [] as string[],
  /** False for someone who clicks past. */
  stays: true,
}));

vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
  Channel: class {
    onmessage: (raw: number[]) => void = () => {};
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: host.ask }));
vi.mock("./useStays", () => ({ useStays: () => host.stays }));
vi.mock("./ClaudeHistory", () => ({ ClaudeHistory: () => null }));
vi.mock("../terminal/createTerminalView", () => ({
  getRootZoom: () => 1,
  terminalFontFamily: () => "monospace",
  createTerminalView: (container: HTMLElement) => {
    const textarea = document.createElement("textarea");
    container.append(textarea);
    container.dataset.terminal = "";
    const off = { dispose: () => {} };
    const term = {
      cols: 80,
      rows: 24,
      options: {},
      modes: { bracketedPasteMode: true },
      textarea,
      onData: (listener: (data: string) => void) => {
        host.type = listener;
        return off;
      },
      onWriteParsed: () => off,
      write: (data: string | Uint8Array, done?: () => void) => {
        host.screen.push(typeof data === "string" ? data : new TextDecoder().decode(data));
        done?.();
      },
      focus: () => textarea.focus(),
      resize: () => {},
      hasSelection: () => false,
      dispose: () => {},
    };
    return {
      term,
      fit: { proposeDimensions: () => ({ cols: 100, rows: 30 }) },
      search: { clearDecorations: () => {} },
      handleCopy: () => {},
      fontReady: Promise.resolve(),
    };
  },
}));

const frame = (kind: number, value: number, text = "") => {
  const head = new DataView(new ArrayBuffer(9));
  head.setUint8(0, kind);
  head.setBigInt64(1, BigInt(value), true);
  return [...new Uint8Array(head.buffer), ...new TextEncoder().encode(text)];
};

const HISTORY = {} as Omit<
  Parameters<typeof ClaudeSessionPane>[0],
  "sessionId" | "workspaceId" | "isRemote" | "environmentError" | "onRetryEnvironment"
>;

/** Who can type once it is on. The same sentence as in Settings. */
const PAIRED = "People on paired machines can read the whole conversation, type and run commands here.";

describe("ClaudeSessionPane", () => {
  let root: Root;
  let box: HTMLDivElement;
  let output: { onmessage: (raw: number[]) => void };
  let live: LiveClaudeSession;
  let openFails: string | null;
  let chatPage: ClaudeChatPage;

  const calls = (command: string) =>
    host.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
  const button = (name: string) =>
    [...box.querySelectorAll("button")].find(
      (b) => (b.getAttribute("aria-label") ?? b.textContent) === name,
    );
  const menuItem = (name: string) =>
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((b) => b.textContent === name);
  /** Something from the menu at the session's name. */
  const pick = async (name: string) => {
    await click("More for Cart");
    const item = menuItem(name);
    if (!item) throw new Error(`no menu item ${name} in: ${document.body.textContent}`);
    await act(async () => {
      item.click();
      await new Promise((done) => setTimeout(done));
    });
  };
  const click = async (name: string) => {
    const target = button(name);
    if (!target) throw new Error(`no button ${name} in: ${box.textContent}`);
    await act(async () => target.click());
  };
  const change = (over: Partial<LiveClaudeSession>) =>
    act(async () => {
      live = { ...live, ...over };
      useAppStore.getState().applyClaudeSessionChanged(live);
    });
  const show = (isRemote = false) =>
    act(async () => {
      root.render(
        <>
          <ClaudeSessionPane
            sessionId="s1"
            workspaceId="w1"
            isRemote={isRemote}
            environmentError={null}
            onRetryEnvironment={() => {}}
            {...HISTORY}
          />
          <RowMenu />
        </>,
      );
    });

  beforeEach(() => {
    chatPage = page({ started: true });
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.spyOn(console, "error").mockImplementation(() => {});
    const { connectionId: _, ...session } = makeEntry({ permission_mode: "bypass" });
    live = session;
    openFails = null;
    host.screen = [];
    host.stays = true;
    host.ask.mockClear();
    host.invoke.mockReset().mockImplementation(async (command, args) => {
      if (command === "open_claude_session") {
        if (openFails) throw openFails;
        output = args?.onOutput as typeof output;
        return { session: live, reused: false };
      }
      if (command === "set_claude_session_shared") return { ...live, shared: args?.shared };
      if (command.includes("pinned_prompts")) return [];
      if (command === "open_claude_chat") return chatPage;
      if (command === "list_claude_session_activity") return { entries: [], more: false };
      return null;
    });
    useAppStore.setState({
      workspaces: [makeWorkspace("w1")],
      sessionsByWorkspace: {
        w1: [{ id: "s1", workspace_id: "w1", name: "Cart", status: "Active" } as ChatSession],
      },
      selectedSessionIdByWorkspaceId: { w1: "s1" },
      selectedWorkspaceId: "w1",
      localServerRunning: true,
      rowMenu: null,
      claudeSessions: {},
      claudeSessionEnds: {},
      claudeSessionLastExit: {},
      claudeStopsAsked: {},
      claudeNoticesSeen: {},
      claudeHistoryOpen: {},
      claudeSentOpen: {},
      claudeChats: {},
      claudeViews: {},
      claudeNotSent: {},
      claudeCommands: {},
      claudeDefaultView: "chat",
      chatDrafts: {},
      chatInputPrefill: null,
      queuedMessages: {},
      chatMessages: {},
      lastMissingCli: null,
      claudeSignIn: null,
      claudeSignInChangedAt: 0,
      claudeKeyChangedAt: 0,
      claudeKeyUnchecked: {},
      claudeTerminalSignIns: {},
      pendingChatPrompts: [],
    });
    box = document.createElement("div");
    document.body.append(box);
    root = createRoot(box);
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    box.remove();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  const terminals = () => box.querySelectorAll("[data-terminal]");
  const showTerminal = async () => {
    await click("Terminal");
    await act(async () => {});
  };

  it("takes part from the chat without a terminal and without output", async () => {
    await show();
    expect(calls("open_claude_session")).toEqual([
      { chatSessionId: "s1", cols: 120, rows: 40, output: false, onOutput: expect.anything() },
    ]);
    expect(terminals()).toHaveLength(0);
    expect(document.activeElement?.hasAttribute("data-chat-input")).toBe(true);
    // An older machine sends it anyway.
    await act(async () => output.onmessage(frame(0, 2, "hi")));
    expect(host.screen).toEqual([]);
  });

  it("takes part again when the session is gone without an end", async () => {
    useAppStore.setState({ chatDrafts: { s1: "go on" } });
    await show();
    // Such as a list from before Claude started, which came late.
    await act(async () => useAppStore.getState().replaceClaudeSessions(null, []));
    expect(calls("open_claude_session")).toHaveLength(2);
    await click("Send message");
    expect(calls("send_chat_message")).toMatchObject([{ content: "go on" }]);
  });

  it("says that Claude starts also before the session is there", async () => {
    vi.useFakeTimers();
    chatPage = page({ started: false });
    const answer = host.invoke.getMockImplementation();
    let join = () => {};
    host.invoke.mockImplementation(async (command, args) => {
      if (command === "open_claude_session") await new Promise<void>((done) => (join = done));
      return answer?.(command, args);
    });
    try {
      await show();
      await act(async () => void (await vi.advanceTimersByTimeAsync(3000)));
      expect(useAppStore.getState().claudeSessions.s1).toBeUndefined();
      expect(box.textContent).toContain("Starting Claude");
    } finally {
      // The next one waits for its turn.
      await act(async () => join());
      vi.useRealTimers();
    }
  });

  it("starts nothing again in a workspace that was put to sleep", async () => {
    await show();
    useAppStore.setState({ workspaces: [{ ...makeWorkspace("w1"), sleeping: true }] });
    await act(async () => output.onmessage(frame(3, 0)));
    expect(calls("open_claude_session")).toHaveLength(1);
  });

  it("builds the terminal for the person who switches to it, and drops it again", async () => {
    await show();
    await showTerminal();
    expect(terminals()).toHaveLength(1);
    const joins = () => calls("open_claude_session").map((args) => args?.output !== false);
    expect(joins()).toEqual([false, true]);
    expect(Object.keys(calls("open_claude_session")[1] ?? {}).sort()).toEqual([
      "chatSessionId",
      "cols",
      "onOutput",
      "rows",
    ]);
    await act(async () => output.onmessage(frame(0, 2, "hi")));
    expect(host.screen).toEqual(["hi"]);

    await click("Chat");
    await act(async () => {});
    expect(terminals()).toHaveLength(0);
    expect(joins()).toEqual([false, true, false]);
    // For the others the person was there all the time.
    expect(calls("leave_claude_session")).toEqual([]);
  });

  it("keeps the chat in sight until the terminal has something to show", async () => {
    await show();
    await showTerminal();
    const messageBox = () => box.querySelector("textarea[placeholder]");
    expect(terminals()).toHaveLength(1);
    expect(messageBox()).not.toBeNull();
    expect(messageBox()?.closest("[inert]")).not.toBeNull();
    expect(box.textContent).not.toContain("Starting Claude");
    await act(async () => {
      output.onmessage(frame(1, 2, "hi"));
      await new Promise((drawn) => setTimeout(drawn, 60));
    });
    expect(messageBox()).toBeNull();

    // A terminal that stays silent is shown as it is.
    await click("Chat");
    await showTerminal();
    expect(messageBox()).not.toBeNull();
    await act(async () => {
      await new Promise((later) => setTimeout(later, 750));
    });
    expect(messageBox()).toBeNull();
  });

  it("stops Claude with Escape from the chat", async () => {
    await show();
    await change({ state: "running" });
    await act(async () => {
      document.activeElement?.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
      );
    });
    expect(calls("write_claude_session")).toEqual([{ chatSessionId: "s1", data: "\x1b" }]);
    expect(terminals()).toHaveLength(0);
  });

  it("keeps the conversation of a Claude that ended while the chat was shown", async () => {
    await show();
    await act(async () => output.onmessage(frame(3, 1)));
    expect(box.querySelector("[data-chat-input]")).not.toBeNull();
    expect(box.textContent).toContain("Claude stopped with code 1");
    expect(terminals()).toHaveLength(0);
  });

  it("starts nothing for someone who clicks past", async () => {
    host.stays = false;
    await show();
    expect(calls("open_claude_session")).toHaveLength(0);
    expect(document.activeElement?.hasAttribute("data-chat-input")).toBe(true);
    host.stays = true;
    await show();
    expect(calls("open_claude_session")).toHaveLength(1);
  });

  it("says that a message was not sent while the person was elsewhere", async () => {
    useAppStore.setState({ claudeNotSent: { s1: true } });
    await show();
    expect(box.querySelector('[role="alert"]')?.textContent).toContain("did not reach Claude");
    expect(useAppStore.getState().claudeNotSent.s1).toBe(false);
  });

  it("says why it was not sent, in the host's sense", async () => {
    act(() => useAppStore.getState().setClaudeNotSent("s1", true, "Claude did not confirm the message. Look"));
    await show();
    const alert = box.querySelector('[role="alert"]')?.textContent;
    expect(alert).toContain("Check the conversation before you send it again.");
    expect(alert).not.toContain("did not reach");

    // The next one goes through.
    await act(async () => useAppStore.getState().enqueueChatPrompt("s1", "again"));
    expect(box.querySelector('[role="alert"]')).toBeNull();
  });

  it("leads to the terminal when Claude asks something there that nobody knew of", async () => {
    await show();
    const answer = host.invoke.getMockImplementation()!;
    host.invoke.mockImplementation(async (command, args) => {
      if (command === "send_chat_message") throw "Claude is waiting for an answer in its terminal";
      return answer(command, args);
    });
    const field = box.querySelector<HTMLTextAreaElement>("[data-chat-input]")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, "go on");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => {
      field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    });
    expect(box.querySelector('[role="alert"]')?.textContent).toContain(
      "Not sent: Claude is asking something in its terminal.",
    );
    expect(field.value).toBe("go on");
    await click("Open terminal");
    expect(terminals()).toHaveLength(1);
    expect(box.querySelector('[role="alert"]')).toBeNull();
  });

  it("delivers Vietnamese typed with backspaces in order and complete", async () => {
    await show();
    await showTerminal();
    const typed = [..."tieng", "\x7f", "\x7f", "\x7f", "ế", "n", "g", " ", "Vie", "\x7f", "ệ", "t"];
    await act(async () => typed.forEach((data) => host.type(data)));
    expect(calls("write_claude_session").map((args) => args?.data).join("")).toBe(typed.join(""));
  });

  it("says what Remote means before it is on, and turns it on without a dialog", async () => {
    await show();
    await click("Remote");
    expect(box.textContent).toContain(PAIRED);
    await act(async () => box.querySelector<HTMLElement>('[role="switch"]')?.click());
    expect(calls("set_claude_session_shared")).toEqual([{ chatSessionId: "s1", shared: true }]);
    expect(box.querySelector('[role="switch"]')?.getAttribute("aria-checked")).toBe("true");
    expect(host.ask).not.toHaveBeenCalled();
  });

  it("offers to share the machine first when that is off", async () => {
    useAppStore.setState({ localServerRunning: false });
    live = { ...live, shared: true };
    await show();
    await click("Remote");
    const toggle = box.querySelector<HTMLButtonElement>('[role="switch"]');
    expect(toggle?.disabled).toBe(true);
    // Nobody can come in, whatever the session is set to.
    expect(toggle?.getAttribute("aria-checked")).toBe("false");
    await click("Turn on Share this machine");
    expect(calls("start_local_server")).toHaveLength(1);
  });

  it("opens the panel when the menu asks for it", async () => {
    useAppStore.setState({ localServerRunning: false });
    await show();
    await pick("Remote…");
    expect(box.querySelector('[role="dialog"]')?.textContent).toContain("Turn on Share this machine");
    expect(useAppStore.getState().remotePanelAsked).toBeNull();
  });

  it("leaves the keyboard with Claude when a button above is clicked", async () => {
    await show();
    const press = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    button("Remote")?.dispatchEvent(press);
    expect(press.defaultPrevented).toBe(true);
  });

  it("notes auto mode for root once per session", async () => {
    live = { ...live, permission_mode: "auto_root" };
    await show();
    const note = "Claude does not allow bypass as root. Opened in auto mode.";
    expect(box.querySelector('[role="note"]')?.textContent).toContain(note);
    await act(async () => box.querySelector<HTMLElement>('[role="note"] button')?.click());
    await change({ state: "running" });
    expect(box.textContent).not.toContain(note);
  });

  it("names the others with their role, and one thing they do in the same place", async () => {
    useAppStore.setState({ claudeDefaultView: "terminal" });
    await show();
    const thuy = { id: "c-1", name: "Mai", role: "BA" };
    const more = ["An", "Lan", "Binh"].map((name) => ({ id: name, name, role: "" }));
    await change({
      shared: true,
      viewers: [...live.viewers, thuy, ...more],
      last_send: { viewer: thuy, at_ms: 0 },
    });
    const people = box.querySelector('button[aria-label^="With"]');
    // Each name has the dot of its own person in front.
    const shown = [...people!.children].map((part) => part.textContent);
    expect(shown).toEqual(["MMai - BA", "AAn", "+2"]);
    expect(people?.getAttribute("aria-label")).toBe("With Mai - BA, An, Lan, Binh");
    const activity = () => people?.parentElement?.previousElementSibling?.textContent;
    expect(activity()).toContain("Last sent by Mai");
    await change({ typing: ["c-1"] });
    expect(activity()).toBe("Typing: Mai");
    // In the chat every message has its sender.
    await change({ typing: [] });
    await click("Chat");
    expect(activity()).toBeUndefined();
  });

  it("asks before it stops Claude for others, and only then", async () => {
    await show();
    await change({ viewers: [...live.viewers, { id: "c-1", name: "An", role: "" }] });
    host.ask.mockResolvedValueOnce(false);
    await pick("Stop Claude");
    expect(host.ask).toHaveBeenCalledTimes(1);
    expect(host.ask).toHaveBeenCalledWith(
      expect.any(String),
      expect.objectContaining({ okLabel: "Stop", cancelLabel: "Cancel" }),
    );
    expect(calls("stop_claude_session")).toEqual([]);
    await change({ viewers: live.viewers.slice(0, 1) });
    await pick("Stop Claude");
    expect(host.ask).toHaveBeenCalledTimes(1);
    expect(calls("stop_claude_session")).toEqual([{ chatSessionId: "s1" }]);
  });

  describe("when Claude Code asks something before it starts", () => {
    const TRUST: ClaudeStartQuestion = {
      id: "q1",
      kind: "trust",
      title: "Trust this repository?",
      lines: ["Files here can run code without asking."],
      path: "C:/Users/mai/work/shop",
      options: ["No, exit", "Yes, I trust this repository"],
    };
    const dialog = () => box.querySelector<HTMLElement>('[role="dialog"]');
    /** Longer than a click that was meant for what was there before. */
    const read = () => act(() => new Promise<void>((done) => setTimeout(done, 450)));
    const showAsked = async (question: ClaudeStartQuestion, isRemote = false) => {
      chatPage = page({ started: false, question });
      useAppStore.setState({ claudeTrustRefused: {}, claudeViews: {}, claudeChats: {} });
      await show(isRemote);
      await act(async () => output.onmessage(frame(0, 0)));
      await act(async () => {});
    };

    it("shows the folder, stands on Cancel and answers only what the person clicks", async () => {
      await showAsked(TRUST);
      expect(dialog()?.textContent).toContain("Trust this folder?");
      expect(dialog()?.textContent).toContain("C:/Users/mai/work/shop");
      expect(dialog()?.textContent).toContain(TRUST.lines[0]);
      expect(document.activeElement?.textContent).toBe("Cancel");
      // It just appeared: this click was meant for something else.
      await click("Trust folder");
      expect(calls("answer_claude_question")).toEqual([]);
      await read();
      await click("Trust folder");
      expect(calls("answer_claude_question")).toEqual([
        { chatSessionId: "s1", questionId: "q1", option: "Yes, I trust this repository" },
      ]);
    });

    it("says why the session didn't open after Cancel, and asks again", async () => {
      await showAsked(TRUST);
      await read();
      await click("Cancel");
      expect(calls("answer_claude_question")).toMatchObject([{ option: "No, exit" }]);
      await act(async () => output.onmessage(frame(3, 1)));
      expect(box.textContent).toContain("Not opened, because the folder isn't trusted");
      await click("Ask again");
      expect(box.textContent).not.toContain("Not opened");
    });

    it("can be put away without an answer, and comes back", async () => {
      await showAsked(TRUST);
      await act(async () => {
        dialog()?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
      });
      expect(dialog()).toBeNull();
      expect(calls("answer_claude_question")).toEqual([]);
      expect(calls("write_claude_session")).toEqual([]);
      await click("Show question");
      expect(dialog()).not.toBeNull();
    });

    it.each([TRUST, { ...TRUST, kind: "other" as const, path: null, options: ["Skip", "Go on"] }])(
      "lets only the host decide: $kind",
      async (question) => {
        await showAsked(question, true);
        expect(dialog()?.textContent).toContain("Waiting for");
        expect(dialog()?.textContent).toContain(TRUST.lines[0]);
        for (const label of ["Trust folder", "Cancel", "Skip", "Go on"]) {
          expect(button(label)).toBeUndefined();
        }
      },
    );

    it("shows any other question in Claude Code's own words, with nothing chosen", async () => {
      await showAsked({
        id: "q2",
        kind: "other",
        title: "WARNING: Claude Code running in Bypass Permissions mode",
        lines: ["In Bypass Permissions mode, Claude Code will not ask.", "By proceeding, you accept all responsibility."],
        path: null,
        options: ["No, exit", "Yes, I accept"],
      });
      expect(dialog()?.textContent).toContain("By proceeding, you accept all responsibility.");
      expect(document.activeElement).toBe(dialog());
      expect(button("Yes, I accept")?.dataset.variant).toBe("secondary");
    });

    describe("and when it only needs time", () => {
      const wait = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
      const inTerminal = () => box.textContent?.includes("Claude Code asks something here");
      beforeEach(async () => {
        vi.useFakeTimers();
        chatPage = page({ started: false });
        useAppStore.setState({ claudeTrustRefused: {}, claudeViews: {}, claudeChats: {} });
        await show();
        await act(async () => output.onmessage(frame(0, 0)));
        await wait(0);
      });
      afterEach(() => void vi.useRealTimers());

      it("stays in the chat, however slow the computer is", async () => {
        expect(box.textContent).not.toContain("Starting Claude");
        await wait(3000);
        expect(box.textContent).toContain("Starting Claude");
        expect(inTerminal()).toBe(false);
        await wait(20_000);
        expect(inTerminal()).toBe(false);
        expect(box.textContent).toContain("Claude is taking long to start");
        await click("Open terminal");
        expect(useAppStore.getState().claudeViews.s1.chosen).toBe("terminal");
      });

      it("takes a message, which waits in the line until Claude is there", async () => {
        await act(async () => useAppStore.getState().setChatInputPrefill("go on"));
        await click("Send message");
        expect(calls("send_chat_message")).toMatchObject([{ content: "go on" }]);
      });

      it("takes none while Claude asks something in the terminal", async () => {
        const waiting = { reason: "question" as const, detail: "Select login method:", since_ms: 1 };
        await act(async () => useAppStore.getState().setChatInputPrefill("go on"));
        await change({ waiting: { ...waiting, at_start: true } });
        expect(button("Send message")?.disabled).toBe(true);
      });

      it("goes to the terminal for what only the terminal can show", async () => {
        const waiting = { reason: "question" as const, detail: "Select login method:", since_ms: 1 };
        await change({ waiting: { ...waiting, at_start: true } });
        // The question may still come, to be shown here.
        await wait(500);
        expect(inTerminal()).toBe(false);
        await wait(500);
        expect(inTerminal()).toBe(true);
        // The next step of the login is no list.
        await change({ waiting: null });
        await wait(1000);
        expect(inTerminal()).toBe(true);
      });
    });

    it("goes to the terminal when the question is no longer the one on screen", async () => {
      await showAsked(TRUST);
      await read();
      host.invoke.mockImplementationOnce(async () => Promise.reject("QUESTION_CHANGED"));
      await click("Trust folder");
      await act(async () => {});
      expect(dialog()).toBeNull();
      expect(box.textContent).toContain("Claude Code asks something here");
    });
  });

  it("says that Claude ended, and opens it again", async () => {
    await show();
    await act(async () => output.onmessage(frame(3, 1)));
    expect(box.textContent).toContain("Claude stopped with code 1");
    await click("Restart");
    expect(calls("open_claude_session")).toHaveLength(2);
    expect(box.textContent).not.toContain("code 1");
  });

  it("doesn't call it a failure when the person stopped Claude", async () => {
    await show();
    await pick("Stop Claude");
    await act(async () => output.onmessage(frame(3, 129)));
    expect(box.textContent).toContain("Session ended");
    expect(box.textContent).not.toContain("129");
    expect(box.querySelector('header [data-sign="failed"]')).toBeNull();
    await click("Restart");
    await act(async () => output.onmessage(frame(3, 7)));
    expect(box.textContent).toContain("Claude stopped with code 7");
    expect(box.querySelector('header [data-sign="failed"]')).not.toBeNull();
  });

  it("says why Claude could not start, and tries again", async () => {
    openFails = "The folder no longer exists.";
    await show();
    expect(box.querySelector('[role="alert"]')?.textContent).toContain(openFails);
    openFails = null;
    await click("Try again");
    expect(box.querySelector('[role="alert"]')).toBeNull();
    expect(calls("open_claude_session")).toHaveLength(2);
  });

  it("offers the install options when Claude is missing", async () => {
    openFails = "Claude CLI is not installed.";
    useAppStore.setState({
      lastMissingCli: {
        tool: "claude",
        display_name: "Claude CLI",
        purpose: "",
        platform: "windows",
        install_options: [],
      },
    });
    await show();
    expect(box.textContent).toContain("Claude is not installed");
    expect(button("View install options")).toBeDefined();
  });

  it("tells the person when keys did not arrive, until they do", async () => {
    await show();
    await showTerminal();
    host.invoke.mockRejectedValueOnce("gone");
    await act(async () => host.type("a"));
    expect(box.querySelector('[role="alert"]')?.textContent).toContain("Type them again");
    await act(async () => host.type("b"));
    expect(box.querySelector('[role="alert"]')).toBeNull();
  });

  it("tells in its header what still runs when the turn is over", async () => {
    await show();
    const sign = () => box.querySelector("header [data-sign]")?.getAttribute("data-sign");
    const over = { state: "idle", waiting: { reason: "done", detail: null, since_ms: 1 } } as const;
    await change({ ...over, in_background: { helpers: 2, commands: 1 } });
    expect(sign()).toBe("running");
    expect(box.querySelector("header")?.textContent).toContain("2 subagents working");
    await change({ ...over, in_background: { helpers: 0, commands: 1 } });
    expect(sign()).toBe("background");
    await change({ ...over, in_background: undefined });
    expect(sign()).toBeUndefined();
  });

  it("says who else stopped Claude", async () => {
    await show();
    await act(async () => output.onmessage(frame(3, -1)));
    await change({ state: "exited", stopped_by: { id: "c-1", name: "Mai", role: "BA" } });
    expect(box.textContent).toContain("Stopped by Mai - BA");
    expect(box.querySelector('header [data-sign="failed"]')).toBeNull();
    expect(button("Restart")).toBeDefined();
  });

  it("opens the sent messages from both places, and gives the keyboard back", async () => {
    useAppStore.setState({ claudeDefaultView: "terminal" });
    await show();
    const terminal = document.activeElement;
    const panel = () => box.querySelector('[role="dialog"]');
    await click("History");
    expect(button("History")?.getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(panel()?.querySelector("input"));
    // The terminal stays as it is behind it.
    expect(terminal?.closest("[inert]")).toBeNull();
    expect(calls("resize_claude_session")).toEqual([]);
    await click("History");
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(terminal);

    const thuy = { id: "c-1", name: "Mai", role: "BA" };
    await change({ viewers: [...live.viewers, thuy], last_send: { viewer: thuy, at_ms: 0 } });
    const last = [...box.querySelectorAll("button")].find((b) =>
      b.textContent === `Last sent by Mai, ${formatTime(0, "en")}`,
    );
    await act(async () => last?.click());
    expect(panel()).not.toBeNull();
  });

  it("offers no history of a machine that keeps none", async () => {
    // An older version: the session doesn't tell its newest prompt.
    await show(true);
    expect(button("History")).toBeUndefined();
    await change({ last_prompt: null });
    expect(button("History")).toBeDefined();
  });

  it("keeps a queued message that could not be sent in sight", async () => {
    await show();
    useAppStore.setState({
      queuedMessages: { s1: [{ id: "q1", content: "run the tests\nthen commit", failed: true }] },
    });
    await act(async () => {});
    expect(box.querySelector('[role="alert"]')?.textContent).toContain("Not sent: run the tests…");
    await click("Retry");
    expect(useAppStore.getState().queuedMessages.s1[0].failed).toBeUndefined();
    expect(box.querySelector('[role="alert"]')).toBeNull();
  });

  const NOT_SIGNED_IN = "Claude is not signed in on this machine. Open Owlroom there to sign in.";

  it("shows how to sign in, and Claude's own way in the terminal", async () => {
    openFails = NOT_SIGNED_IN;
    await show();
    expect(box.querySelector('[role="group"]')?.getAttribute("aria-label")).toBe("Sign in to Claude");
    expect(box.querySelector('[data-sign="failed"]')).not.toBeNull();
    // The terminal was put away once: it comes all the same.
    useAppStore.setState({ claudeViews: { s1: { chosen: null, called: null, declined: "start" } } });
    openFails = null;
    await click("Use the terminal instead");
    await act(async () => {});
    expect(calls("use_claude_terminal")).toEqual([{ chatSessionId: "s1" }]);
    expect(box.querySelector('[aria-label="Sign in to Claude"]')).toBeNull();
    expect(terminals()).toHaveLength(1);
  });

  it("stays at Claude's own sign-in, and keeps a message until that is done", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    let signedIn = false;
    const answer = host.invoke.getMockImplementation()!;
    host.invoke.mockImplementation(async (command, args) =>
      command === "is_claude_signed_in" ? signedIn : answer(command, args),
    );
    openFails = NOT_SIGNED_IN;
    useAppStore.setState({ pendingChatPrompts: [] });
    useAppStore.getState().enqueueChatPrompt("s1", "Fix the rounding");
    await show();
    openFails = null;
    await click("Use the terminal instead");
    // Claude has started, which ends every other reason for the terminal.
    await act(async () => {});
    expect(useAppStore.getState().claudeSessions.s1).toBeDefined();
    expect(terminals()).toHaveLength(1);
    await act(async () => vi.advanceTimersByTimeAsync(10_000));
    expect(calls("send_chat_message")).toEqual([]);
    const waits = "Your message is sent when you are signed in.";
    expect(box.textContent).toContain(waits);

    // Nobody is asked while nobody looks.
    const hidden = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    const before = calls("is_claude_signed_in").length;
    await act(async () => vi.advanceTimersByTimeAsync(10_000));
    expect(calls("is_claude_signed_in")).toHaveLength(before);
    hidden.mockRestore();

    // A key saved now is not in the Claude that runs already.
    await act(async () => useAppStore.setState({ claudeSignIn: { in_use: true, saved: null } }));
    expect(box.textContent).toContain("The API key is used after a restart. Your message is sent then.");
    expect(button("Restart")).toBeDefined();

    signedIn = true;
    await act(async () => vi.advanceTimersByTimeAsync(3000));
    expect(calls("send_chat_message")).toHaveLength(1);
    expect(box.textContent).not.toContain(waits);
    expect(terminals()).toHaveLength(1);
    const asked = calls("is_claude_signed_in").length;
    await act(async () => vi.advanceTimersByTimeAsync(10_000));
    expect(calls("is_claude_signed_in")).toHaveLength(asked);
    vi.useRealTimers();
  });

  it("starts once somebody signed in, wherever that was", async () => {
    openFails = NOT_SIGNED_IN;
    await show();
    openFails = null;
    await act(async () => useAppStore.getState().retrySignedOut());
    expect(box.querySelector('[aria-label="Sign in to Claude"]')).toBeNull();
    expect(calls("open_claude_session")).toHaveLength(2);
  });

  it("keeps a message until somebody signed in, and sends it once", async () => {
    openFails = NOT_SIGNED_IN;
    useAppStore.setState({ pendingChatPrompts: [] });
    useAppStore.getState().enqueueChatPrompt("s1", "Fix the rounding");
    await show();
    expect(calls("send_chat_message")).toEqual([]);
    expect(useAppStore.getState().pendingChatPrompts).toHaveLength(1);
    openFails = null;
    await act(async () => useAppStore.getState().retrySignedOut());
    await act(async () => {});
    expect(calls("send_chat_message")).toHaveLength(1);
    expect(JSON.stringify(calls("send_chat_message")[0])).toContain("Fix the rounding");
    expect(useAppStore.getState().pendingChatPrompts).toEqual([]);
  });

  it("tells a guest who can sign in, without a form", async () => {
    openFails = NOT_SIGNED_IN;
    await show(true);
    const end = box.querySelector('[role="alert"]');
    expect(end?.textContent).toContain("Claude is not signed in on that machine");
    expect(end?.querySelector("code")?.textContent).toBe("claude auth login");
    expect(box.querySelector('[role="radiogroup"][aria-label="How to sign in"]')).toBeNull();
    expect(calls("is_claude_signed_in")).toEqual([]);
    openFails = null;
    await click("Try again");
    expect(box.textContent).not.toContain("Claude is not signed in");
  });

  const saved = { last4: "9Kd2", base_url: "https://gw.example.com", host: "gw.example.com", check: "accepted" as const };
  const turnFailed = (key: "refused" | "gone") =>
    change({ waiting: { reason: "failed", detail: null, since_ms: 5, key } });

  it("leads to the key that was refused, until it is changed", async () => {
    useAppStore.setState({ claudeSignIn: { in_use: true, saved } });
    await show();
    await turnFailed("refused");
    expect(box.querySelector('[role="alert"]')?.textContent).toContain("gw.example.com refused the saved API key.");
    await click("Change key");
    const { settingsSection, settingsFocus } = useAppStore.getState();
    expect([settingsSection, settingsFocus]).toEqual(["claude", "claude-api-key"]);
    // This session keeps its key when new ones sign in another way.
    await act(async () => useAppStore.getState().setClaudeSignIn({ in_use: false, saved }));
    expect(box.textContent).toContain("refused the saved API key");
    await act(async () => useAppStore.getState().setClaudeSignIn({ in_use: false, saved }, true));
    expect(box.textContent).not.toContain("refused the saved API key");
  });

  it("offers a restart when the key is gone", async () => {
    await show();
    await turnFailed("gone");
    const strip = [...box.querySelectorAll('[role="alert"]')].find((s) => s.textContent?.includes("removed or changed"));
    // The key may still be there.
    expect(strip?.textContent).toContain("or other settings send Claude to another address");
    expect(strip?.querySelector("button")?.textContent).toBe("Restart");
    // One that rests starts by itself.
    await change({ resting: true });
    expect(box.textContent).not.toContain("removed or changed");
    await change({ resting: undefined });
    await click("Restart");
    expect(calls("stop_claude_session")).toHaveLength(1);
  });

  it("says once that a key could not be checked", async () => {
    useAppStore.setState({ claudeSignIn: { in_use: true, saved }, claudeKeyUnchecked: { s1: "gw.example.com" } });
    await show();
    const strip = () =>
      [...box.querySelectorAll('[role="status"]')].find((s) => s.textContent?.includes("couldn't check it with gw.example.com"));
    expect(strip()).toBeDefined();
    await act(async () => strip()?.querySelector<HTMLButtonElement>('[aria-label="Dismiss"]')?.click());
    expect(strip()).toBeUndefined();
  });

  it("tells guests nothing about the key", async () => {
    useAppStore.setState({ claudeSignIn: { in_use: true, saved } });
    await show(true);
    await turnFailed("refused");
    expect(box.textContent).not.toContain("gw.example.com");
  });

  it("leaves the session without ending Claude", async () => {
    await show();
    await act(async () => root.render(null));
    expect(calls("leave_claude_session")).toHaveLength(1);
    expect(calls("stop_claude_session")).toEqual([]);
  });
});
