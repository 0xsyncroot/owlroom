import { beforeEach, expect, it, vi } from "vitest";

const remote = vi.hoisted(() => vi.fn());
vi.mock(import("../../services/tauri/remoteRouting"), async (load) => ({
  ...(await load()),
  viaSession: remote,
}));

import { useAppStore } from "../../stores/useAppStore";
import { sendClaudePrompt } from "./sendClaudePrompt";

beforeEach(() => {
  remote.mockReset().mockResolvedValue(undefined);
  useAppStore.setState({ claudeSessions: {}, claudeTeams: {} });
});

const sent = () => remote.mock.calls[0].slice(0, 3);

it("leaves empty lists out for the other machine", async () => {
  await sendClaudePrompt("s1", "7 days", []);
  expect(sent()).toEqual(["s1", "send_chat_message", { content: "7 days" }]);
});

it("names the files it mentions and those attached", async () => {
  const picture = { filename: "a.png", media_type: "image/png", data_base64: "AA==" };
  await sendClaudePrompt("s1", "look at @src/a.ts", [picture]);
  expect(sent()[2]).toEqual({
    content: "look at @src/a.ts",
    mentioned_files: ["src/a.ts"],
    attachments: [picture],
  });
});
