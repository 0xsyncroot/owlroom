// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession, Workspace } from "../../types";
import type { AttachmentInput } from "../../types/chat";
import { makeEntry } from "../claude-session/testing";
import { dispatchChatMessage } from "./chatMessageDispatch";

const invoke = vi.hoisted(() =>
  vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke,
}));

const file: AttachmentInput = { filename: "a.png", media_type: "image/png", data_base64: "AA==" };

function setUp(connectionId: string | null) {
  const workspace = { id: "w1", remote_connection_id: connectionId } as Workspace;
  const chat = { id: "s1", workspace_id: "w1", agent_status: "Idle" } as ChatSession;
  useAppStore.setState({
    workspaces: [workspace],
    sessionsByWorkspace: { w1: [chat] },
    claudeSessions: { s1: makeEntry({ connectionId }) },
    selectedModel: { s1: "opus" },
    chatMessages: {},
    toasts: [],
  });
}

describe("a message for a Claude terminal", () => {
  beforeEach(() => {
    invoke.mockReset().mockResolvedValue(null);
  });

  it("takes its files along, and says nothing about the model", async () => {
    setUp(null);
    await dispatchChatMessage({
      sessionId: "s1",
      content: " Look at @src/a.ts ",
      attachments: [file],
    });
    expect(invoke.mock.calls).toHaveLength(1);
    const [command, args] = invoke.mock.calls[0];
    expect(command).toBe("send_chat_message");
    expect(Object.fromEntries(Object.entries(args ?? {}).filter(([, v]) => v !== null))).toEqual({
      sessionId: "s1",
      content: "Look at @src/a.ts",
      mentionedFiles: ["src/a.ts"],
      attachments: [file],
    });
    expect(useAppStore.getState().chatMessages.s1).toBeUndefined();
  });

  it("takes them to the machine that runs the session", async () => {
    setUp("conn");
    await dispatchChatMessage({ sessionId: "s1", content: "", attachments: [file] });
    expect(invoke.mock.calls).toHaveLength(1);
    const [command, args] = invoke.mock.calls[0];
    expect(command).toBe("send_remote_command");
    expect(args).toMatchObject({
      connectionId: "conn",
      method: "send_chat_message",
      params: { chat_session_id: "s1", content: "", attachments: [file] },
    });
    // An older host refuses the message for a null here.
    expect(Object.keys(args?.params as object)).not.toContain("mentioned_files");
    expect(Object.keys(args?.params as object)).not.toContain("model");
  });

  it("says so when it did not arrive", async () => {
    setUp(null);
    invoke.mockRejectedValue("gone");
    await expect(dispatchChatMessage({ sessionId: "s1", content: "Hi" })).rejects.toBe("gone");
    expect(useAppStore.getState().toasts).toHaveLength(1);
    expect(useAppStore.getState().toasts[0].message).toContain("did not reach Claude");
  });

  it("names the agent that it did not reach", async () => {
    setUp(null);
    useAppStore.setState({ claudeSessions: { s1: makeEntry({ agent: "codex" }) } });
    invoke.mockRejectedValue("gone");
    await expect(dispatchChatMessage({ sessionId: "s1", content: "Hi" })).rejects.toBe("gone");
    expect(useAppStore.getState().toasts[0].message).toContain("did not reach Codex");
  });
});
