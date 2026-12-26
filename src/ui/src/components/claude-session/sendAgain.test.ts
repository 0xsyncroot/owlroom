import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatPage, ClaudePromptEntry } from "../../types/claudeChat";
import { sendAgainAfterBreak } from "./sendAgain";

const openClaudeChat = vi.hoisted(() => vi.fn());
vi.mock("../../services/tauri", async (original) => ({
  ...(await original<object>()),
  sendRemoteCommand: async (_: string, method: string) =>
    method === "open_claude_chat" ? openClaudeChat() : undefined,
}));

const prompt = (id: string, text: string): ClaudePromptEntry =>
  ({ id, kind: "prompt", text, images: 0, at_ms: 1 }) as ClaudePromptEntry;
const page = (texts: string[], more: Partial<ClaudeChatPage> = {}) =>
  openClaudeChat.mockResolvedValue({
    entries: [prompt("e1", "Before"), ...texts.map((text, i) => prompt(`n${i}`, text))],
    queued: [],
    ...more,
  });
const BROKE = "Connection closed before the server responded";
const AWAY = "Remote connection c1 is not connected";

beforeEach(() => {
  vi.useFakeTimers();
  openClaudeChat.mockReset();
  useAppStore.setState({
    activeRemoteIds: ["c1"],
    reconnectingRemoteIds: [],
    claudeChats: { s1: { entries: [prompt("e1", "Before")] } as never },
  });
});
afterEach(() => vi.useRealTimers());

async function sending(send: () => Promise<void>, text = "Ask @Mai") {
  const end = sendAgainAfterBreak("s1", "c1", text, send).then(() => "sent", String);
  await vi.runAllTimersAsync();
  return end;
}

test("a message that was lost with the line goes again once the machine is back", async () => {
  useAppStore.setState({ activeRemoteIds: [], reconnectingRemoteIds: ["c1"] });
  setTimeout(() => useAppStore.setState({ activeRemoteIds: ["c1"], reconnectingRemoteIds: [] }), 9000);
  page(["Something else"]);
  const send = vi.fn().mockRejectedValueOnce(BROKE).mockResolvedValue(undefined);
  expect(await sending(send)).toBe("sent");
  expect(send).toHaveBeenCalledTimes(2);
});

test.each([
  ["the conversation", () => page(["Ask +Mai"])],
  ["Claude's queue", () => page([], { queued: [{ text: "Ask +Mai", from: null }] })],
])("one that %s has does not go twice", async (_, has) => {
  has();
  const send = vi.fn().mockRejectedValue(BROKE);
  expect(await sending(send)).toBe("sent");
  expect(send).toHaveBeenCalledTimes(1);
});

test("nobody can tell whether a command arrived, but one that never left goes again", async () => {
  const send = vi.fn().mockRejectedValueOnce(BROKE);
  expect(await sending(send, "/compact")).toBe(BROKE);
  const later = vi.fn().mockRejectedValueOnce(AWAY).mockResolvedValue(undefined);
  expect(await sending(later, "/compact")).toBe("sent");
  expect(later).toHaveBeenCalledTimes(2);
  expect(openClaudeChat).not.toHaveBeenCalled();
});

test("the text comes back when the machine does not, or says no", async () => {
  const refused = vi.fn().mockRejectedValue("Claude has ended");
  expect(await sending(refused)).toBe("Claude has ended");
  useAppStore.setState({ activeRemoteIds: [] });
  const send = vi.fn().mockRejectedValue(AWAY);
  expect(await sending(send)).toBe(AWAY);
  useAppStore.setState({ reconnectingRemoteIds: ["c1"] });
  expect(await sending(send)).toBe(AWAY);
  expect(send).toHaveBeenCalledTimes(2);
});
