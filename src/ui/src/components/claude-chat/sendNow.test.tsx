// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeHeld } from "../../types/claudeChat";
import { makeEntry } from "../claude-session/testing";
import { EMPTY_CHAT, type ClaudeChatState } from "./chatState";
import { ClaudeChatView } from "./ClaudeChatView";
import { prompt, text, tool } from "./testing";
import { useClaudeSending } from "./useClaudeSending";

const calls = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: calls.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let box: HTMLElement;
let root: Root;
const onStop = vi.fn();
const chatOf = (more: Partial<ClaudeChatState>): ClaudeChatState => ({
  ...EMPTY_CHAT,
  status: "ready",
  started: true,
  entries: [prompt("p", "Go"), text("a", "On it"), tool("t", "Bash", {}, { status: "running" })],
  ...more,
});

function Chat({ working }: { working: boolean }) {
  const chat = useAppStore((s) => s.claudeChats.a);
  const send = useClaudeSending("a", chat, working, onStop);
  return (
    <ClaudeChatView
      sessionId="a"
      workspaceId="w1"
      isRemote={false}
      chat={chat}
      onScreen
      ready
      working={working}
      onReload={() => {}}
      onSend={send}
      onSendFailed={() => {}}
      onStop={onStop}
      onOpenTerminal={() => {}}
    />
  );
}
const show = (working: boolean, more: Partial<ClaudeChatState> = {}) =>
  act(async () => {
    useAppStore.setState({
      claudeChats: { a: chatOf(more) },
      claudeSessions: { a: makeEntry({ chat_session_id: "a", state: working ? "running" : "idle" }) },
    });
    root.render(<Chat working={working} />);
  });
const change = (more: Partial<ClaudeChatState>) =>
  act(async () => useAppStore.setState({ claudeChats: { a: chatOf(more) } }));
const input = () => box.querySelector<HTMLTextAreaElement>("[data-chat-input]")!;
const button = (name: string) =>
  [...box.querySelectorAll("button")].filter((b) => b.textContent === name || b.getAttribute("aria-label") === name);
const type = (words: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(input(), words);
    input().dispatchEvent(new Event("input", { bubbles: true }));
  });
const ctrlEnter = () =>
  act(async () => {
    input().dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }),
    );
  });
const waits = (words: string, from: string | null = null) => ({ text: words, from });

beforeEach(() => {
  calls.invoke.mockReset().mockResolvedValue([]);
  onStop.mockReset();
  useAppStore.setState({ claudePendingPrompts: {}, claudePlaces: {}, chatDrafts: {} });
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
  useAppStore.setState({ claudeChats: {}, claudeSessions: {}, claudePendingPrompts: {} });
});

it("shows what an agent wrote as a line that opens, also while it waits", async () => {
  const words = "**Halfway**, about 6 more minutes.\n\nNo problem found.";
  const from = "abf37a8e527b09808";
  await show(true, { queued: [{ text: words, from, agent: true }, { text: "Done", from: "Analysis", agent: true }] });
  const lines = [...box.querySelectorAll<HTMLButtonElement>("button[aria-expanded]")];
  const [first, second] = lines.filter((line) => line.textContent?.startsWith("Message from"));
  expect(first.textContent).toBe("Message from an agent: Halfway, about 6 more minutes. No problem found.");
  expect(second.textContent).toBe("Message from Analysis: Done");
  expect(box.textContent).not.toContain(from);
  expect(box.textContent?.match(/Waiting for Claude/g)).toHaveLength(2);
  // Nobody can send it at once or take it back.
  expect(button("Send now")).toHaveLength(0);
  await act(async () => first.click());
  expect(first.getAttribute("aria-expanded")).toBe("true");
  expect(document.getElementById(first.getAttribute("aria-controls")!)?.querySelector("strong")?.textContent).toBe("Halfway");
});

it("offers it once for all that wait, and only while Claude works", async () => {
  await show(true, { queued: [waits("First"), waits("Second"), waits("Hello", "Lead")] });
  expect(button("Send now")).toHaveLength(1);
  expect(box.querySelectorAll("[data-pending]")[1].textContent).toContain("Send now");
  await act(async () => button("Send now")[0].click());
  expect(onStop).toHaveBeenCalledTimes(1);
  // A second press would stop the turn that begins with the message.
  expect(button("Send now")[0].disabled).toBe(true);
  await show(false, { queued: [waits("First")] });
  expect(button("Send now")).toHaveLength(0);
});

it("sends with Ctrl+Enter, and stops once Claude has the message in its queue", async () => {
  await show(true);
  expect(input().placeholder).toBe("Ctrl+Enter to send now");
  expect(button("Stop this turn")).toHaveLength(1);
  await type("Use the other table");
  expect(button("Stop this turn")).toHaveLength(0);
  await ctrlEnter();
  expect(calls.invoke.mock.calls.some(([, args]) => JSON.stringify(args ?? {}).includes("other table"))).toBe(true);
  expect(onStop).not.toHaveBeenCalled();
  await change({ queued: [waits("Use the other table")] });
  expect(onStop).toHaveBeenCalledTimes(1);
});

it("doesn't stop the turn that begins with the message", async () => {
  await show(true);
  await type("Use the other table");
  await ctrlEnter();
  const { entries } = chatOf({});
  await change({ entries: [...entries, prompt("q", "Use the other table")] });
  expect(onStop).not.toHaveBeenCalled();
});

it("just sends when Claude is idle", async () => {
  await show(false);
  expect(input().placeholder).toBe("Message Claude");
  await type("Hello");
  await ctrlEnter();
  await change({ queued: [waits("Hello")] });
  expect(onStop).not.toHaveBeenCalled();
});

it("shows Claude's tasks once, also when a new message came after them", async () => {
  const todos = [{ content: "Write the tests", status: "pending", activeForm: "x" }];
  const entries = [prompt("p", "Go"), tool("t", "TodoWrite", { todos }), prompt("q", "And this")];
  const lists = () => [...box.querySelectorAll("section")].filter((s) => s.textContent?.includes("Write the tests"));
  await show(true, { entries });
  expect(lists()).toHaveLength(1);
  expect(lists()[0].closest("[data-turn]")).toBeNull();
  await show(false, { entries });
  expect(lists()).toHaveLength(1);
  expect(lists()[0].closest("[data-turn]")).not.toBeNull();
});

it("shows at once what somebody else sends, and who it is", async () => {
  const coming = [
    { by: "c7", text: "Use the other table", images: 0, files: [], sender: { name: "Mai", role: "BA", color: 1 } },
    { by: "c8", text: "", images: 2, files: ["plan.md"], sender: { name: "Binh", role: null, color: 2 } },
    { by: "local", text: "Mine from elsewhere", images: 0, files: [], sender: null },
  ];
  await show(true, { coming });
  const shown = [...box.querySelectorAll("[data-pending]")].map((b) => b.textContent);
  expect(shown).toEqual([
    "Mai - BAUse the other tableWaiting for Claude",
    expect.stringMatching(/^Binh.*plan\.md.*2 images.*Waiting for Claude$/),
    // Beside the ones of others.
    "YouMine from elsewhereWaiting for Claude",
  ]);
  // Claude does not have them yet, so there is nothing to stop a turn for.
  expect(button("Send now")).toHaveLength(0);

  const queued = [{ text: "Use the other table", from: null, by: "c7", sender: coming[0].sender }];
  await change({ queued });
  expect(box.querySelector("[data-pending]")?.textContent).toBe("Mai - BAUse the other tableSend nowEditCancel");
});

it("doesn't name the only person there is", async () => {
  const sender = { name: "Mai", role: "BA", color: 1 };
  const mine = { by: "local", text: "Go on", images: 0, files: [], sender: null };
  await show(true, { coming: [mine], queued: [{ text: "Typed", from: null, by: "local", sender: null }] });
  const shown = () => [...box.querySelectorAll("[data-pending]")].map((b) => b.textContent);
  expect(shown()).toEqual(["TypedSend nowEditCancel", "Go onWaiting for Claude"]);
  // Somebody who typed in the terminal is known too.
  await change({ coming: [mine], queued: [{ text: "Typed", from: null, by: "c7", sender }] });
  expect(shown()).toEqual(["Mai - BATypedSend nowEditCancel", "YouGo onWaiting for Claude"]);
});

it("lets everybody write while it waits for one person", async () => {
  await show(false);
  await act(async () =>
    useAppStore.setState({
      claudeSessions: {
        a: makeEntry({ chat_session_id: "a", state: "idle", waiting_for: [{ name: "Mai", role: "BA", color: 1 }] }),
      },
    }),
  );
  expect(box.textContent).toContain("Waiting for Mai - BA");
  expect(input().disabled || input().readOnly).toBe(false);
  await type("Go on without the table");
  await ctrlEnter();
  expect(calls.invoke).toHaveBeenCalledWith(
    "send_chat_message",
    expect.objectContaining({ sessionId: "a", content: "Go on without the table" }),
  );
});

/** `text` waits in Claude's queue, sent from this window. */
const ownWaits = async (...texts: string[]) => {
  useAppStore.setState({
    claudePendingPrompts: { a: texts.map((text, i) => ({ id: `o${i}`, text, after: "p" })) },
  });
  await show(true, { queued: texts.map((text) => waits(text)) });
};
const gives = (text: string, not_sent: string[] = []) =>
  calls.invoke.mockImplementation(async (command) =>
    command === "take_back_claude_message" ? { text, not_sent } : [],
  );
const takenBack = () =>
  calls.invoke.mock.calls.flatMap(([command, args]) => (command === "take_back_claude_message" ? [args] : []));
const key = (name: string, more: KeyboardEventInit = {}) =>
  act(async () => {
    input().dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...more }));
    await new Promise((resolve) => requestAnimationFrame(resolve));
  });

it("cancels a waiting message", async () => {
  await ownWaits("First", "Wrong one");
  gives("Wrong one");
  expect(button("Cancel")).toHaveLength(2);
  await act(async () => button("Cancel")[1].click());
  expect(takenBack()).toEqual([{ chatSessionId: "a", text: "Wrong one" }]);
  expect(input().value).toBe("");
  expect(useAppStore.getState().claudePendingPrompts.a.map(({ text }) => text)).toEqual(["First"]);
});

it("says why a message waits, and its sender may cancel it until it goes in", async () => {
  const mai = { name: "Mai", role: "BA", color: 1 };
  const one = (text: string, held?: ClaudeHeld) => ({ by: "c7", text, images: 0, files: [], sender: mai, held });
  const all = [
    one("a", "question"),
    one("b", "typing"),
    one("c", "starting"),
    one("d", "busy"),
    one("e", "turn"),
    one("f"),
  ];
  await show(false, { coming: all });
  const shown = () => [...box.querySelectorAll("[data-pending]")].map((b) => b.textContent);
  expect(shown()).toEqual([
    "Mai - BAaWaiting until Claude's question is answeredEditCancel",
    "Mai - BAbWaiting: someone is typing in the terminalOpen terminalEditCancel",
    "Mai - BAcWaiting until Claude has startedEditCancel",
    "Mai - BAdWaiting: Claude is not responding yetOpen terminalEditCancel",
    "Mai - BAeWaiting for ClaudeEditCancel",
    // It goes in right now.
    "Mai - BAfWaiting for Claude",
  ]);
  gives("b");
  await act(async () => button("Cancel")[1].click());
  expect(takenBack()).toEqual([{ chatSessionId: "a", text: "b" }]);
});

it("can cancel a message that waits for an answer, but not edit it in the box of the answer", async () => {
  const mine = { by: "local", text: "Then go on", images: 0, files: [], sender: null };
  const queued = [waits("Earlier")];
  await show(true, { ask: { id: "a1", kind: "confirm", questions: [{ question: "Run it?", options: [{ label: "Yes" }] }] } as never, queued, coming: [{ ...mine, held: "question" }] });
  const shown = [...box.querySelectorAll("[data-pending]")].map((b) => b.textContent);
  expect(shown).toEqual(["EarlierWaiting for Claude", "Then go onWaiting until Claude's question is answeredCancel"]);
});

it("puts a waiting message back into the box to edit it", async () => {
  await ownWaits("First", "Wrong one");
  await type("Half a thought");
  gives("Wrong one", ["First"]);
  await act(async () => button("Edit")[1].click());
  // Another one that Claude did not take again is not lost either.
  expect(input().value).toBe("First\n\nWrong one\n\nHalf a thought");
});

it("says why a message can't be taken back, and leaves it", async () => {
  await ownWaits("Quick");
  const addToast = vi.fn();
  useAppStore.setState({ addToast });
  calls.invoke.mockImplementation((command) =>
    command === "take_back_claude_message" ? Promise.reject("Claude has this message already.") : Promise.resolve([]),
  );
  await act(async () => button("Edit")[0].click());
  expect(addToast).toHaveBeenCalledWith("Claude has this message already.");
  expect(input().value).toBe("");
  expect(useAppStore.getState().claudePendingPrompts.a).toHaveLength(1);
});

it("takes the newest waiting message back with Up in an empty box", async () => {
  await ownWaits("First", "Wrong one");
  gives("Wrong one");
  await type("x");
  await key("ArrowUp", { ctrlKey: true });
  expect(takenBack()).toHaveLength(0);
  await type("");
  await key("ArrowUp");
  expect(takenBack()).toEqual([{ chatSessionId: "a", text: "Wrong one" }]);
  expect(input().value).toBe("Wrong one");
});

it("goes through sent messages with Up and Down, and gives the draft back", async () => {
  await show(false, { entries: [prompt("p", "One"), text("a", "Ok"), prompt("q", "Two\nlines"), text("b", "Ok")] });
  await type("Draft");
  await key("ArrowUp");
  expect(input().value).toBe("Two\nlines");
  await key("ArrowUp");
  expect(input().value).toBe("One");
  await key("ArrowDown");
  await key("ArrowDown");
  expect(input().value).toBe("Draft");
  // Changed, it is a text of its own: the keys move in it.
  await key("ArrowUp");
  await type("Two\nlines more");
  await key("ArrowDown");
  expect(input().value).toBe("Two\nlines more");
});
