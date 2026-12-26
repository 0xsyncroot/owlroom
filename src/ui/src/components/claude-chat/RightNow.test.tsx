// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it } from "vitest";
import "../../i18n";
import type { TrackedTask } from "../../hooks/useTaskTracker";
import { useAppStore } from "../../stores/useAppStore";
import { makeEntry } from "../claude-session/testing";
import { RightNow } from "./RightNow";
import { TaskCard } from "./TaskCard";
import { prompt, tool } from "./testing";
import { groupTurns } from "./turns";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
let box: HTMLElement;
let root: Root;
beforeEach(() => {
  useAppStore.setState({ claudePlaces: {}, claudeSessions: { a: makeEntry({ chat_session_id: "a" }) } });
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
});

const list = (count: number): TrackedTask[] =>
  Array.from({ length: count }, (_, i) => ({
    id: `${i}`,
    description: `Task ${i}`,
    status: i < 2 ? "completed" : i === 2 ? "in_progress" : "pending",
    source: "todo",
  }));
const signs = () => [...box.querySelectorAll('li [role="img"]')].map((e) => e.getAttribute("aria-label"));
const turning = () => box.querySelectorAll("li [data-working-sign]").length;

it("shows a short list whole, and dots that turn only while Claude works", () => {
  act(() => root.render(<TaskCard id="t" tasks={list(4)} live />));
  expect(signs()).toEqual(["Done", "Done", "In progress", "Not started"]);
  expect(turning()).toBe(1);
  expect(box.querySelector("button")).toBeNull();
  act(() => root.render(<TaskCard id="t" tasks={list(4)} live={false} />));
  expect(turning()).toBe(0);
});

it("folds a long list to its current task, and remembers that it was opened", () => {
  act(() => root.render(<TaskCard key="1" id="t" tasks={list(7)} live />));
  expect(box.querySelectorAll("li")).toHaveLength(0);
  expect(box.textContent).toContain("Task 2");
  act(() => box.querySelector("button")!.click());
  expect(box.querySelectorAll("li")).toHaveLength(7);
  act(() => root.render(<TaskCard key="2" id="t" tasks={list(7)} live />));
  expect(box.querySelectorAll("li")).toHaveLength(7);
});

it("says what runs while Claude works, and whom it waits for after that", () => {
  const turns = groupTurns([
    prompt("p", "Go"),
    tool("a", "Bash", { command: "x", description: "Building the app" }, { status: "running" }),
  ]);
  const show = (working: boolean) =>
    act(() => root.render(<RightNow sessionId="a" turn={turns.at(-1)} tasks={null} working={working} writing={false} />));
  show(true);
  expect(box.textContent).toContain("Building the app");
  show(false);
  expect(box.textContent).toBe("");
  act(() =>
    useAppStore.setState({
      claudeSessions: {
        a: makeEntry({ chat_session_id: "a", waiting_for: [{ name: "Mai", role: "BA", color: 1 }] }),
      },
    }),
  );
  expect(box.textContent).toContain("Waiting for Mai - BA");
});

it("says that the model service fails, and that Claude goes on trying", () => {
  const show = () =>
    act(() => root.render(<RightNow sessionId="a" turn={undefined} tasks={null} working writing={false} />));
  const retry = (attempt: string | null) =>
    act(() =>
      useAppStore.setState({
        claudeSessions: { a: makeEntry({ chat_session_id: "a", retry: { why: "529 Overloaded", attempt } }) },
      }),
    );
  show();
  expect(box.textContent).toContain("Working");
  retry("3/10");
  expect(box.textContent).toContain("529 Overloaded. Claude is trying again (3/10)");
  retry(null);
  expect(box.textContent).toContain("529 Overloaded. Claude is trying again");
  expect(box.textContent).not.toContain("(");
});
