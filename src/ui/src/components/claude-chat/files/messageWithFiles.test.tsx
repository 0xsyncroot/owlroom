// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../../i18n";
import { useAppStore } from "../../../stores/useAppStore";
import { makeEntry } from "../../claude-session/testing";
import type { ClaudeChatState } from "../chatState";
import { EMPTY_CHAT } from "../chatState";
import { ClaudeChatView } from "../ClaudeChatView";
import { prompt } from "../testing";
import type { SendToClaude } from "../useClaudeSending";
import { MAX_FILES } from "./chatFiles";

const calls = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: calls.invoke,
}));
// A plain page: files come from its own events.
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => {
    throw new Error("not in the app");
  },
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let box: HTMLElement;
let root: Root;
const onSend = vi.fn<SendToClaude>();

function show(chat: Partial<ClaudeChatState> = {}) {
  act(() =>
    root.render(
      <ClaudeChatView
        sessionId="s1"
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
const labelled = (label: string) =>
  [...box.querySelectorAll<HTMLElement>("[aria-label]")].find((e) => e.getAttribute("aria-label") === label);
/** Until nothing changes any more: a busy computer reads files slowly. */
async function settle() {
  for (let same = 0, before = ""; same < 4; ) {
    await act(() => new Promise((done) => setTimeout(done, 10)));
    same = document.body.innerHTML === before ? same + 1 : 0;
    before = document.body.innerHTML;
  }
}
const picture = (name = "shot.png") => new File(["x"], name, { type: "image/png" });

async function give(kind: "paste" | "drop", files: File[], text = "") {
  const event = new Event(kind, { bubbles: true, cancelable: true });
  const data = { files, types: ["Files"], getData: () => text };
  Object.assign(event, { [kind === "paste" ? "clipboardData" : "dataTransfer"]: data });
  await act(async () => void input().dispatchEvent(event));
  await settle();
  return event;
}
const press = (key: string) =>
  act(async () => void input().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));

beforeEach(() => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  calls.invoke.mockReset().mockResolvedValue([]);
  onSend.mockReset().mockResolvedValue();
  useAppStore.setState({
    chatDrafts: {},
    pendingAttachmentsBySession: {},
    claudePendingPrompts: {},
    claudeSessions: { s1: makeEntry({ chat_session_id: "s1" }) },
  });
  vi.stubGlobal("IntersectionObserver", undefined);
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
  show();
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("sends a pasted picture without a word and takes any other file dropped", async () => {
  expect((await give("paste", [picture()])).defaultPrevented).toBe(true);
  await give("drop", [new File(["{}"], "data.bin")]);
  expect(labelled("Open shot.png")).toBeTruthy();
  expect(box.textContent).toContain("data.bin");
  await press("Enter");
  const [text, files] = onSend.mock.calls[0];
  expect(text).toBe("");
  expect(files).toMatchObject([
    { filename: "shot.png", media_type: "image/png", data_base64: "eA==" },
    { filename: "data.bin", media_type: "application/octet-stream" },
  ]);
  expect(labelled("Open shot.png")).toBeUndefined();
});

it("leaves the picture of a copied cell alone", async () => {
  expect((await give("paste", [picture("image.png")], "a\tb")).defaultPrevented).toBe(false);
  expect(labelled("Open image.png")).toBeUndefined();
});

it("removes the last one with Backspace, any with its button", async () => {
  await give("paste", [picture("a.png"), picture("b.png")]);
  await press("Backspace");
  expect(labelled("Open b.png")).toBeUndefined();
  await act(async () => labelled("Remove a.png")!.click());
  expect(labelled("Open a.png")).toBeUndefined();
  expect(document.activeElement).toBe(input());
});

it("names what doesn't fit and takes the rest", async () => {
  await give("paste", Array.from({ length: MAX_FILES + 1 }, (_, i) => picture(`${i}.png`)));
  // They are read one after the other.
  await act(() =>
    vi.waitFor(
      () => {
        expect(box.querySelectorAll("li").length).toBe(MAX_FILES);
        expect(box.querySelector('[role="alert"]')?.textContent).toContain(`${MAX_FILES}.png`);
      },
      { timeout: 4000 },
    ),
  );
});

it("gives the files back when they did not arrive", async () => {
  onSend.mockRejectedValue("offline");
  await give("paste", [picture()]);
  await press("Enter");
  await settle();
  expect(labelled("Open shot.png")).toBeTruthy();
});

it("shows the files of a message, and opens a picture", async () => {
  calls.invoke.mockImplementation(async (command) =>
    command === "load_claude_chat_file" ? { media_type: "image/png", data_base64: "eA==" } : [],
  );
  const files = [
    { index: 0, name: "screen.png", kind: "image" as const, media_type: "image/png" },
    { index: 1, name: "report.pdf", kind: "file" as const, media_type: null },
  ];
  show({ entries: [prompt("p", "", { images: 1, files })] });
  await settle();
  expect(calls.invoke).toHaveBeenCalledWith(
    "load_claude_chat_file",
    expect.objectContaining({ entryId: "p", index: 0 }),
  );
  expect(box.querySelector('[class*="bubble"]')).toBeNull();
  expect(box.textContent).toContain("report.pdf");
  await act(async () => labelled("Open screen.png")!.click());
  expect(document.querySelector('[role="dialog"]')).toBeTruthy();
});
