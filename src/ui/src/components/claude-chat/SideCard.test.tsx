// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeSideQuestion } from "../../types/claudeChat";
import { makeEntry } from "../claude-session/testing";
import { cleanupUi, renderUi } from "../ui/test-render";
import { EMPTY_CHAT, takeEvent, type ClaudeChatState } from "./chatState";
import { ClaudeChatView } from "./ClaudeChatView";
import { changed } from "./testing";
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

const side = (more: Partial<ClaudeSideQuestion> = {}): ClaudeSideQuestion => ({
  id: "q1", question: "how long does it take?", answer: "Two parts:\n- the core\n- the app", open: true, ...more,
});
const onOpenTerminal = vi.fn();
let box: HTMLElement;

function View({ chat }: { chat: ClaudeChatState }) {
  useClaudeSending("s1", chat, false, () => {});
  return (
    <ClaudeChatView
      sessionId="s1"
      workspaceId="w1"
      isRemote={false}
      chat={chat}
      onScreen
      ready
      working={false}
      onReload={() => {}}
      onSend={async () => {}}
      onSendFailed={() => {}}
      onStop={() => {}}
      onOpenTerminal={onOpenTerminal}
    />
  );
}
async function show(more: Partial<ClaudeChatState>) {
  await cleanupUi();
  const chat = { ...EMPTY_CHAT, status: "ready", started: true, ...more } as ClaudeChatState;
  box = (await renderUi(<View chat={chat} />)).container;
}
const card = () => box.querySelector("[role=region][aria-labelledby]");
const button = (name: string) => [...card()!.querySelectorAll("button")].find((b) => b.textContent === name);
const answers = () => calls.invoke.mock.calls.filter(([name]) => name === "answer_claude_question").map(([, args]) => args);

beforeEach(() => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  calls.invoke.mockReset().mockResolvedValue([]);
  onOpenTerminal.mockReset();
  useAppStore.setState({ claudeSessions: { s1: makeEntry() }, claudeCommands: {}, claudeViews: {} });
});
afterEach(async () => {
  await cleanupUi();
  vi.restoreAllMocks();
});

it("shows the side question and its answer, and closes them", async () => {
  await show({ side: side() });
  expect(card()!.textContent).toContain("how long does it take?");
  expect(card()!.textContent).toContain("- the core\n- the app");
  expect(button("Open terminal")).toBeUndefined();
  // Messages can be written meanwhile.
  expect(box.querySelector<HTMLTextAreaElement>("[data-chat-input]")!.disabled).toBe(false);
  await act(async () => button("Close")!.click());
  expect(answers()).toEqual([expect.objectContaining({ questionId: "q1", option: "close" })]);
  await show({ side: null });
  expect(card()).toBeNull();
});

it("says that Claude still answers, and where the rest of a long answer is", async () => {
  await show({ side: side({ answer: "", answering: true }) });
  expect(card()!.textContent).toContain("Claude is answering");
  await show({ side: side({ cut: true }) });
  expect(card()!.textContent).toContain("in the terminal");
  await act(async () => button("Open terminal")!.click());
  expect(onOpenTerminal).toHaveBeenCalledOnce();
  // The app has closed it there: only /btw opens it again.
  await show({ side: side({ cut: true, open: false }) });
  expect(card()!.textContent).toContain("/btw");
  expect(button("Open terminal")).toBeUndefined();
});

it("leads to the terminal when it can't be closed from here", async () => {
  calls.invoke.mockImplementation(async (name) => {
    if (name === "answer_claude_question") throw "Claude is waiting for an answer in its terminal";
    return [];
  });
  await show({ side: side() });
  await act(async () => button("Close")!.click());
  expect(card()!.querySelector("[role=alert]")!.textContent).toContain("Esc");
  expect(button("Open terminal")).toBeDefined();
});

it("says what a message waits for", async () => {
  const coming = [
    { by: "local", text: "Go on", images: 0, files: [], sender: null, held: "question" as const },
  ];
  await show({ side: side({ answering: true }), coming });
  expect(box.textContent).toContain("Waiting until the side question is answered");
  await show({ side: side({ open: false }), coming });
  expect(box.textContent).not.toContain("Waiting until the side question is answered");
});

it("stays in the chat after /btw: the card is all there is to see", async () => {
  await show({});
  const { setClaudeCommand } = useAppStore.getState();
  act(() => setClaudeCommand("s1", { after: null, menuAfterMs: 10_000 }));
  // An older one that is closed says nothing about this one.
  await show({ side: side({ open: false }) });
  expect(useAppStore.getState().claudeCommands.s1).toBeTruthy();
  await show({ side: side({ answering: true }) });
  expect(useAppStore.getState().claudeCommands.s1 ?? null).toBeNull();
});

it("goes with the news of the session", () => {
  const chat = { ...EMPTY_CHAT, status: "ready", epoch: 1, seq: 10 } as ClaudeChatState;
  const { chat: asked } = takeEvent(chat, changed({ side: side() }));
  expect(asked.side).toEqual(side());
  const { chat: same } = takeEvent(asked, changed({ seq: 12, side: side() }));
  expect(same.side).toBe(asked.side);
  expect(takeEvent(same, changed({ seq: 13 })).chat.side).toBeNull();
});
