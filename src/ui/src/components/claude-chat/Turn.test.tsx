// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import type { ClaudeNoteEntry, ClaudePromptEntry } from "../../types/claudeChat";
import { ChatSurfaceContext, type ChatSurface } from "./chatSurface";
import { prompt } from "./testing";
import { Turn } from "./Turn";
import { groupTurns } from "./turns";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** As on a machine that joined Hung's session as Mai. */
const surface: ChatSurface = {
  sessionId: "s1",
  worktreePath: null,
  hold: () => {},
  openFile: undefined,
  resolveFilePath: undefined,
  nameOf: ({ sender }) => (!sender ? "Hung" : sender.name === "Mai" ? null : sender.name),
};
let box: HTMLElement;
let root: Root;
const show = (entry: ClaudePromptEntry | ClaudeNoteEntry) =>
  act(() =>
    root.render(
      <ChatSurfaceContext.Provider value={surface}>
        <Turn turn={groupTurns([entry])[0]} live={false} />
      </ChatSurfaceContext.Provider>,
    ),
  );
const name = () => box.querySelector("[title]")?.getAttribute("title");

beforeEach(() => {
  vi.useFakeTimers({ now: 10_000 });
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
  vi.useRealTimers();
});

it("doesn't put the host's name on a new message before its sender is known", () => {
  const sent = prompt("p", "Hi", { at_ms: 10_000 });
  show(sent);
  expect(name()).not.toBe("Hung");
  const bubble = box.querySelector("p");
  show({ ...sent, sender: { name: "An", role: null } });
  expect(name()).toBe("An");
  // The same bubble, not a new one.
  expect(box.querySelector("p")).toBe(bubble);
  show({ ...sent, id: "p2", sender: null });
  act(() => void vi.advanceTimersByTime(5000));
  expect(name()).toBe("Hung");
});

it("names the host at once on an older message", () => {
  show(prompt("p", "Hi", { at_ms: 1000 }));
  expect(name()).toBe("Hung");
});

it("says what helps when a conversation is full", () => {
  const failed = (text: string): ClaudeNoteEntry => ({
    id: "n", at_ms: 1000, kind: "note", note: "error", text, duration_ms: null,
  });
  show(failed("Prompt is too long"));
  expect(box.textContent).toContain("Prompt is too long");
  expect(box.textContent).toContain("Send /compact");
  show(failed("529 Overloaded"));
  expect(box.textContent).toContain("529 Overloaded");
  expect(box.textContent).not.toContain("/compact");
});

it("names nobody for an error when only an older entry could tell", () => {
  const entry: ClaudeNoteEntry = {
    id: "n", at_ms: 1000, kind: "note", note: "error", text: "Prompt is too long", duration_ms: null,
  };
  act(() =>
    root.render(
      <ChatSurfaceContext.Provider value={surface}>
        <Turn turn={groupTurns([entry])[0]} live={false} by={null} />
      </ChatSurfaceContext.Provider>,
    ),
  );
  expect(box.textContent).toContain("The agent reported an error");
  expect(box.textContent).not.toContain("Claude");
  expect(box.textContent).not.toContain("/compact");
});
