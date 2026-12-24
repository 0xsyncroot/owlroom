import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { sendRemoteCommand } from "./remote";

describe("sendRemoteCommand", () => {
  beforeEach(() => invoke.mockReset().mockResolvedValue(null));

  it("leaves out what has no value, and keeps every other", async () => {
    await sendRemoteCommand("c1", "steer_queued_chat_message", {
      chat_session_id: "s1",
      mentioned_files: null,
      attachments: undefined,
      content: "",
      plan_mode: false,
      limit: 0,
      input: { note: null },
    });
    expect(invoke).toHaveBeenCalledWith("send_remote_command", {
      connectionId: "c1",
      method: "steer_queued_chat_message",
      params: { chat_session_id: "s1", content: "", plan_mode: false, limit: 0, input: { note: null } },
    });
  });
});
