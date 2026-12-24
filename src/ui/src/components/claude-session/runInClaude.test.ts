import { beforeEach, expect, it, vi } from "vitest";

const send = vi.hoisted(() => vi.fn());
vi.mock("./sendClaudePrompt", () => ({ sendClaudePrompt: send }));

import { useAppStore } from "../../stores/useAppStore";
import { runInClaude } from "./runInClaude";
import { makeEntry } from "./testing";

beforeEach(() => {
  send.mockReset().mockResolvedValue(undefined);
  useAppStore.setState({
    claudeSessions: { s1: makeEntry({ chat_session_id: "s1", state: "idle", waiting: null }) },
    claudeSessionEnds: {},
    claudeChats: {},
    claudeCommands: {},
  });
});

it("sends the command and knows which ones open something in the terminal", async () => {
  await runInClaude("s1", "/tasks");
  expect(send).toHaveBeenCalledWith("s1", "/tasks");
  expect(useAppStore.getState().claudeCommands.s1).toEqual({ after: null, opensPanel: true });
  await runInClaude("s1", "/compact");
  expect(useAppStore.getState().claudeCommands.s1.opensPanel).toBe(false);
});

it.each([
  ["Claude works", { state: "running" as const }],
  ["Claude asks", { waiting: { reason: "question" as const, detail: null, since_ms: 0 } }],
])("sends nothing while %s", async (_, over) => {
  useAppStore.setState({ claudeSessions: { s1: makeEntry({ chat_session_id: "s1", ...over }) } });
  await expect(runInClaude("s1", "/tasks")).rejects.toThrow();
  expect(send).not.toHaveBeenCalled();
});
