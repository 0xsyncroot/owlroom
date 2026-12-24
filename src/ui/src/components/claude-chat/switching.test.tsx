// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import { makeEntry } from "../claude-session/testing";
import { EMPTY_CHAT, type ClaudeChatState } from "./chatState";
import { ClaudeChatView } from "./ClaudeChatView";
import { prompt, question, text, tool } from "./testing";
import type { SendToClaude } from "./useClaudeSending";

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
const onSend = vi.fn<SendToClaude>();

/** As the app does it: another session is another pane. */
function open(sessionId: string, chat: Partial<ClaudeChatState> = {}) {
  act(() =>
    root.render(
      <ClaudeChatView
        key={sessionId}
        sessionId={sessionId}
        workspaceId="w1"
        isRemote={false}
        chat={{ ...EMPTY_CHAT, status: "ready", started: true, ...chat }}
        onScreen
        ready
        working={false}
        onReload={() => {}}
        onSend={onSend}
        onSendFailed={() => {}}
        onStop={() => {}}
        onOpenTerminal={() => {}}
      />,
    ),
  );
}
const input = () => box.querySelector<HTMLTextAreaElement>("[data-chat-input]")!;
const type = (words: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(input(), words);
    input().dispatchEvent(new Event("input", { bubbles: true }));
  });
const press = (key: string, target: Element = input(), more: KeyboardEventInit = {}) =>
  act(async () => {
    target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...more }));
  });
const later = (ms = 0) => act(() => new Promise((done) => setTimeout(done, ms)));
const file = (id: string) => ({
  id,
  filename: `${id}.txt`,
  media_type: "text/plain",
  data_base64: "eA==",
  size_bytes: 1,
  text_content: null,
});

beforeEach(() => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  calls.invoke.mockReset().mockResolvedValue([]);
  onSend.mockReset().mockResolvedValue();
  useAppStore.setState({
    chatDrafts: {},
    claudePlaces: {},
    claudeAskProgress: {},
    claudeNotSent: {},
    pendingAttachmentsBySession: {},
    claudeSessions: Object.fromEntries(
      ["a", "b"].map((id) => [id, makeEntry({ chat_session_id: id })]),
    ),
  });
  localStorage.clear();
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
  vi.restoreAllMocks();
});

it("keeps the text, the files and the cursor of each session apart", async () => {
  useAppStore.setState({ pendingAttachmentsBySession: { a: [file("plan")] } });
  open("a");
  await type("Look at the plan");
  input().setSelectionRange(5, 7);
  open("b");
  await type("Other work");
  for (let i = 0; i < 10; i++) {
    open("a");
    expect(input().value).toBe("Look at the plan");
    expect(box.textContent).toContain("plan.txt");
    open("b");
    expect(input().value).toBe("Other work");
    expect(box.textContent).not.toContain("plan.txt");
  }
  open("a");
  expect([input().selectionStart, input().selectionEnd]).toEqual([5, 7]);
});

it("doesn't lose a message that fails after the person has left", async () => {
  let fail = (_: string) => {};
  onSend.mockImplementation(() => new Promise((_, reject) => (fail = reject)));
  useAppStore.setState({ pendingAttachmentsBySession: { a: [file("plan")] } });
  open("a");
  await type("First");
  await press("Enter");
  await type("Second");
  open("b");
  await act(async () => fail("offline"));
  expect(input().value).toBe("");
  expect(useAppStore.getState().claudeNotSent).toEqual({ a: true });
  open("a");
  expect(input().value).toBe("First\n\nSecond");
  expect(box.textContent).toContain("plan.txt");
});

it("gives a failed message to the box that is there again", async () => {
  let fail = (_: string) => {};
  onSend.mockImplementation(() => new Promise((_, reject) => (fail = reject)));
  open("a");
  await type("First");
  await press("Enter");
  open("b");
  open("a");
  await type("Second");
  await act(async () => fail("offline"));
  expect(input().value).toBe("First\n\nSecond");
  expect(useAppStore.getState().claudeNotSent.a).toBeUndefined();
});

it("keeps an answer that was begun, and one that failed", async () => {
  const two = question({
    questions: ["One?", "Two?"].map((q) => ({
      question: q,
      header: q,
      multi_select: false,
      options: ["Yes", "No"].map((label) => ({ label, description: "", preview: null })),
    })),
  });
  open("a", { ask: two });
  await later(450);
  const choice = () => [...box.querySelectorAll("button")].find((b) => b.textContent?.includes("Yes"))!;
  await act(async () => choice().click());
  expect(box.querySelector("h3")?.textContent).toBe("Two?");
  open("b");
  open("a", { ask: two });
  expect(box.querySelector("h3")?.textContent).toBe("Two?");
  await later(450);
  let fail = (_: string) => {};
  calls.invoke.mockImplementation((command) =>
    command === "answer_claude_ask" ? new Promise((_, reject) => (fail = reject)) : Promise.resolve([]),
  );
  await type("Maybe");
  await press("Enter");
  open("b");
  await act(async () => fail("offline"));
  open("a", { ask: two });
  expect(input().value).toBe("Maybe");
});

it("keeps opened steps open", async () => {
  const entries = [prompt("p", "Go"), tool("t", "Read"), text("x")];
  open("a", { entries });
  const steps = () => box.querySelector<HTMLElement>("article button[aria-expanded]")!;
  await act(async () => steps().click());
  open("b", { entries });
  expect(steps().getAttribute("aria-expanded")).toBe("false");
  open("a", { entries });
  expect(steps().getAttribute("aria-expanded")).toBe("true");
});

it("saves what is written a moment after the last key", async () => {
  open("a");
  await type("Do not lose this");
  expect(localStorage.getItem("claudette.chatDrafts")).toBeNull();
  await later(450);
  expect(JSON.parse(localStorage.getItem("claudette.chatDrafts")!)).toEqual({ a: "Do not lose this" });
  await type("");
  await later(450);
  expect(localStorage.getItem("claudette.chatDrafts")).toBe("{}");
});

it("selects the conversation with Ctrl+A, not the window, and leaves the box alone", async () => {
  open("a", { entries: [prompt("p", "Hello there"), text("x")] });
  const all = vi.spyOn(Selection.prototype, "selectAllChildren").mockImplementation(() => {});
  const log = box.querySelector('[role="log"]')!;
  await press("a", input(), { ctrlKey: true });
  expect(all).not.toHaveBeenCalled();
  await press("a", log, { ctrlKey: true });
  const [chosen] = all.mock.calls[0];
  expect(chosen.textContent).toContain("Hello there");
  expect((chosen as Element).querySelector("textarea")).toBeNull();
});
