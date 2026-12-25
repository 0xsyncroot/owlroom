// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { SentPrompt } from "../../types/claudeSession";
import { formatTime } from "../scheduler/calendarFormat";
import { SentPromptsPanel } from "./SentPromptsPanel";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args: { beforeId?: number; limit: number }) => Promise<unknown>>(),
  copied: [] as string[],
}));
// A machine that remembers only what was written.
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: async (command: string, args: { beforeId?: number; limit: number }) => {
    if (command === "list_claude_session_activity") throw `Unknown method: ${command}`;
    return host.invoke(command, args);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText: async (text: string) => void host.copied.push(text),
}));

const DAY = 86_400_000;
const NOON = new Date(2026, 11, 24, 12, 5).getTime();

function prompt(id: number, over: Partial<SentPrompt> = {}): SentPrompt {
  return { id, sent_at_ms: NOON, name: "Mai", role: "BA", text: `text ${id}`, ...over };
}
const run = (from: number, to: number) =>
  Array.from({ length: to - from + 1 }, (_, i) => prompt(from + i));

describe("SentPromptsPanel", () => {
  let root: Root;
  let box: HTMLDivElement;
  let all: SentPrompt[];
  const onClose = vi.fn();

  const show = (latest: number | null) =>
    act(async () =>
      root.render(
        <SentPromptsPanel id="p" sessionId="s1" latest={latest} takeFocus onClose={onClose} />,
      ),
    );
  const texts = () => [...box.querySelectorAll("li p")].map((p) => p.textContent);
  const press = (label: string) =>
    act(async () =>
      [...box.querySelectorAll("button")]
        .find((b) => (b.getAttribute("aria-label") ?? b.textContent) === label)
        ?.click(),
    );
  const search = (value: string) =>
    act(async () => {
      const field = box.querySelector("input");
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(field, value);
      field?.dispatchEvent(new Event("input", { bubbles: true }));
    });

  beforeEach(() => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.spyOn(console, "error").mockImplementation(() => {});
    onClose.mockReset();
    // The search is kept for the session.
    useAppStore.setState({ claudeActivityViews: {} });
    host.copied = [];
    all = [];
    host.invoke.mockReset().mockImplementation(async (_command, { beforeId, limit }) =>
      all.filter((p) => beforeId === undefined || p.id < beforeId).slice(-limit),
    );
    box = document.createElement("div");
    document.body.append(box);
    root = createRoot(box);
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    box.remove();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("says who wrote what, and when", async () => {
    all = [
      prompt(1, { sent_at_ms: NOON - DAY, text: "Dòng một\nDòng hai" }),
      prompt(2, { name: "", role: "" }),
    ];
    await show(2);
    expect(host.invoke.mock.calls).toEqual([
      ["list_claude_session_prompts", { chatSessionId: "s1", beforeId: undefined, limit: 100 }],
    ]);
    expect([...box.querySelectorAll("h3")].map((h) => h.textContent)).toEqual([
      "Thursday, December 24",
      "Wednesday, December 23",
    ]);
    expect(texts()).toEqual(["text 2", "Dòng một\nDòng hai"]);
    const [second, first] = box.querySelectorAll("li[data-kind]");
    expect(first.textContent).toContain("Mai - BA");
    expect(second.textContent).toContain("Unknown");
    const time = second.querySelector("time");
    expect(time?.textContent).toBe(formatTime(NOON, "en"));
    expect(time?.title).toContain("Thursday, December 24, 2026");
    await act(async () => first.querySelector<HTMLElement>('[aria-label="Copy message"]')?.click());
    expect(host.copied).toEqual(["Dòng một\nDòng hai"]);
  });

  it("asks again when something new was sent, and for older pages on demand", async () => {
    all = [prompt(1, { text: "the very first" }), ...run(2, 150)];
    await show(150);
    // Only the rows in sight are there.
    expect(texts()[0]).toBe("text 150");
    expect(texts().length).toBeLessThan(100);
    await press("Load older");
    expect(host.invoke.mock.lastCall?.[1].beforeId).toBe(51);
    expect(texts()[0]).toBe("text 150");
    expect(box.textContent).not.toContain("Load older");
    await search("very first");
    expect(texts()).toEqual(["the very first"]);
    await search("");
    all.push(prompt(151, { text: "new" }));
    await show(151);
    await search("new");
    expect(texts()).toEqual(["new"]);
    await search("");
    expect(texts()[0]).toBe("new");
  });

  it("searches text and names without needing the accents", async () => {
    all = [prompt(1, { text: "Sửa đường dẫn" }), prompt(2, { name: "Lan", role: "" }), prompt(3)];
    await show(3);
    await search("duong dan");
    expect(texts()).toEqual(["Sửa đường dẫn"]);
    await search("lan");
    expect(texts()).toEqual(["text 2"]);
    await search("zzz");
    expect(box.textContent).toContain("No matches.");
  });

  it("closes on Escape, which never reaches the app's own Escape", async () => {
    const app = vi.fn();
    window.addEventListener("keydown", app);
    await show(null);
    expect(document.activeElement).toBe(box.querySelector("input"));
    expect(box.textContent).toContain("No messages yet.");
    await act(async () =>
      document.activeElement?.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
      ),
    );
    window.removeEventListener("keydown", app);
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(app).not.toHaveBeenCalled();
  });

  it("tells an older machine from a failure that is worth another try", async () => {
    host.invoke.mockRejectedValueOnce("Unknown method: list_claude_session_prompts");
    await show(null);
    expect(box.textContent).toContain("Update Owlroom there to see the history.");
    expect(box.querySelector("input")).toBeNull();
    expect(document.activeElement).toBe(box.querySelector('[role="dialog"]'));
    expect(box.querySelector('[role="alert"]')).toBeNull();

    host.invoke.mockRejectedValueOnce("connection lost");
    await show(1);
    expect(box.querySelector('[role="alert"]')?.textContent).toContain("History did not load.");
    all = [prompt(1)];
    await press("Retry");
    expect(texts()).toEqual(["text 1"]);
    expect(box.querySelector('[role="alert"]')).toBeNull();
  });
});
