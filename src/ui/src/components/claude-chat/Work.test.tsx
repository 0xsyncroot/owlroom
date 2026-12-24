// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { ChatSurfaceContext, type ChatSurface } from "./chatSurface";
import { peer, task, tool } from "./testing";
import type { WorkEntry } from "./turns";
import { Work } from "./Work";

const colours = vi.hoisted(() => ({ highlightCode: vi.fn(async () => null) }));
vi.mock("../../utils/highlight", () => ({
  getCachedHighlight: () => null,
  highlightCode: colours.highlightCode,
}));
const opened = vi.hoisted(() => ({ openSession: vi.fn() }));
vi.mock("../sessions/sessionActions", () => opened);

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const surface: ChatSurface = {
  sessionId: "lead",
  worktreePath: "/w",
  hold: () => {},
  openFile: undefined,
  resolveFilePath: undefined,
  nameOf: () => null,
};
let box: HTMLElement;
let root: Root;

const show = (...entries: WorkEntry[]) =>
  act(() =>
    root.render(
      <ChatSurfaceContext.Provider value={surface}>
        <Work entries={entries} />
      </ChatSurfaceContext.Provider>,
    ),
  );
const button = (text: string) =>
  [...box.querySelectorAll("button")].find((b) => b.textContent?.includes(text));
const click = (text: string) => act(async () => button(text)!.click());
const session = (id: string, name: string) =>
  ({ id, name, name_edited: true, status: "Active" }) as ChatSession;

beforeEach(() => {
  colours.highlightCode.mockClear();
  opened.openSession.mockClear();
  useAppStore.setState({
    claudePlaces: {},
    sessionsByWorkspace: { w1: [session("lead", "Lead"), session("a", "Analysis")] },
  });
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
});

it("opens one command to its card and colours it only then", async () => {
  show(tool("1", "Bash", { command: "npm test", description: "Run the tests" }, { result: "12 passed" }));
  expect(box.textContent).toBe("Run the tests");
  expect(colours.highlightCode).not.toHaveBeenCalled();
  await click("Run the tests");
  expect([...box.querySelectorAll("code")].map((c) => c.textContent)).toEqual(["npm test", "12 passed"]);
  expect(box.querySelector("[data-prompt-sign]")!.textContent).toBe("npm test");
  expect(colours.highlightCode).toHaveBeenCalledWith("npm test", "bash");
});

it("keeps the open card when a second thing comes", async () => {
  const first = tool("1", "Bash", { command: "npm test" }, { title: "Bash: npm test", result: "12 passed" });
  show(first);
  await click("npm test");
  show(first, tool("2", "Bash", { command: "ls" }, { title: "Bash: ls" }));
  expect(box.textContent).toContain("Ran 2 commands");
  expect(box.textContent).toContain("12 passed");
});

it("shows a sent message as text and leads to its receiver", async () => {
  show(tool("1", "SendMessage", { to: "Analysis", message: "Please **read** it" }, { result: "Sent" }));
  await click("Messaged Analysis");
  expect(box.querySelector("strong")!.textContent).toBe("read");
  expect(box.textContent).not.toContain("{");
  await act(async () => [...box.querySelectorAll("button")].find((b) => b.textContent === "Analysis")!.click());
  expect(opened.openSession).toHaveBeenCalledWith("w1", "a");
});

it("names a sender that is no session of the sidebar without a link", async () => {
  show(peer("q", "Elsewhere", "Which login?"));
  await click("Message from Elsewhere");
  expect(box.textContent).toContain("Which login?");
  expect([...box.querySelectorAll("button")].map((b) => b.textContent)).not.toContain("Elsewhere");
});

it("has nothing to open on an ended background task", () => {
  show(task("d", "Build the app"));
  expect(box.textContent).toBe("Background task finished: Build the app");
  expect(box.querySelector("button")).toBeNull();
});
