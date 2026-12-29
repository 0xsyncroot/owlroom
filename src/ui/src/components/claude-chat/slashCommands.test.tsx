// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SlashCommand } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import { makeEntry } from "../claude-session/testing";
import { cleanupUi, renderUi } from "../ui/test-render";
import { EMPTY_CHAT } from "./chatState";
import { ClaudeChatView } from "./ClaudeChatView";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }),
}));

const skill = (name: string): SlashCommand => ({
  name,
  description: "",
  source: "user",
  group: "skill",
});
const sent = vi.fn();
let answers: (() => Promise<SlashCommand[]>)[];
const asked = () =>
  host.invoke.mock.calls.filter(([command]) => command === "list_slash_commands").length;
const offered = () =>
  [...document.querySelectorAll('[role="option"]')].map((option) => option.textContent);
const box = () => document.querySelector<HTMLTextAreaElement>("[data-chat-input]")!;
const type = (value: string) =>
  act(async () => {
    const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!;
    set.call(box(), value);
    box().setSelectionRange(value.length, value.length);
    box().dispatchEvent(new Event("input", { bubbles: true }));
  });

const show = () => {
  useAppStore.setState({
    claudeSessions: { a: makeEntry({ chat_session_id: "a", state: "idle", waiting: null }) },
  });
  return renderUi(
    <ClaudeChatView
      sessionId="a"
      workspaceId="w1"
      isRemote={false}
      chat={{ ...EMPTY_CHAT, status: "ready", started: true }}
      onScreen
      ready
      working={false}
      onReload={() => {}}
      onSend={async (...args) => void sent(...args)}
      onSendFailed={() => {}}
      onStop={() => {}}
      onOpenTerminal={() => {}}
    />,
  );
};

beforeEach(() => {
  answers = [];
  sent.mockReset();
  host.invoke.mockReset().mockImplementation(async (command) => {
    if (command === "get_session_agents") return null;
    if (command !== "list_slash_commands") return [];
    return (answers.shift() ?? (async () => [skill("last")]))();
  });
  useAppStore.setState({ chatDrafts: {}, claudePlaces: {}, claudeChats: {} });
});
afterEach(cleanupUi);

describe("the list behind /", () => {
  it("has a skill that came after the session was opened", async () => {
    answers = [async () => [skill("old")], async () => [skill("new"), skill("old")]];
    await show();
    expect(asked()).toBe(1);
    await type("/");
    expect(offered()).toEqual(["new", "old"]);
  });

  it("is read once, however much somebody types", async () => {
    await show();
    for (const text of ["/", "/l", "/la", "/las", "/last one"]) await type(text);
    expect(asked()).toBe(2);
    await type("");
    await type("/");
    expect(asked()).toBe(3);
  });

  it("keeps the old one until the new one is there", async () => {
    let late = (_: SlashCommand[]) => {};
    answers = [
      async () => [skill("old")],
      () => new Promise((resolve) => (late = resolve)),
      async () => [skill("newest")],
    ];
    await show();
    await type("/");
    expect(offered()).toEqual(["old"]);
    await act(async () => late([skill("newer")]));
    expect(offered()).toEqual(["newer"]);
    await type("");
    await type("/");
    expect(offered()).toEqual(["newest"]);
  });

  it("shows its own pages for what the terminal has one, and sends nothing", async () => {
    await show();
    const enter = () =>
      act(async () => {
        box().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        box().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      });
    await type("/mcp");
    await enter();
    expect(useAppStore.getState().activeModal).toBe("sessionServers");
    expect(box().value).toBe("");
    await type("/skills");
    await enter();
    expect(useAppStore.getState().activeModal).toBe("sessionSkills");
    useAppStore.getState().closeModal();
    await type("/model");
    await enter();
    expect(document.querySelector('[role="menu"]')?.textContent).toContain("Model");
    expect(sent).not.toHaveBeenCalled();
    // With a name it is a command like any other.
    await type("/model opus");
    await enter();
    expect(sent).toHaveBeenCalledWith(expect.stringContaining("/model opus"), expect.anything());
  });
});
