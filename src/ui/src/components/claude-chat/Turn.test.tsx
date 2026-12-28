// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import type { ClaudeDeliveryEntry, ClaudeIdleEntry, ClaudeNoteEntry, ClaudePromptEntry } from "../../types/claudeChat";
import { ChatSurfaceContext, type ChatSurface } from "./chatSurface";
import { delivery, idle, prompt } from "./testing";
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
const show = (entry: ClaudePromptEntry | ClaudeNoteEntry | ClaudeDeliveryEntry | ClaudeIdleEntry) =>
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

it("says what became of a message to another session, apart from what people wrote", () => {
  show(delivery("d", "held"));
  const note = () => box.querySelector("[role=note]")!;
  expect(note().textContent).toMatch(/^web.*held there/);
  expect(box.querySelector("p")).toBeNull();
  show(delivery("e", "lost", "", "It was never approved."));
  expect(note().textContent).toBe(
    "Another sessionThe message was not delivered.It was never approved.",
  );
  // A state that only a newer machine knows.
  show({ ...delivery("f", "held"), state: "later" as ClaudeDeliveryEntry["state"] });
  expect(note().textContent).toContain("not delivered");
});

it("says that another session is done, which nobody here wrote", () => {
  show(idle("i", { session: "YC3 khoá theo ca", text: "Xong code." }));
  const note = () => box.querySelector("[role=note]")!;
  expect(note().textContent).toMatch(/^YC3 khoá theo ca.*Has finished.*Xong code\.$/);
  expect(note().querySelector("button")).toBeNull();
  show(idle("j", { session: "", done: false }));
  expect(note().textContent).toMatch(/^Another session.*will not come any more/);
});
