// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeAsk } from "../../types/claudeChat";
import { makeEntry } from "../claude-session/testing";
import { ClaudeChatView } from "./ClaudeChatView";
import { EMPTY_CHAT, type ClaudeChatState } from "./chatState";
import { question } from "./testing";

const calls = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: calls.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const plan = (): ClaudeAsk => question({ kind: "plan", questions: [], plan: "1. Do it" });
const permission = (): ClaudeAsk =>
  question({ kind: "confirm", questions: [], tool: "Bash", detail: "rm -r build" });

let box: HTMLElement;
let root: Root;
const onSend = vi.fn(() => Promise.resolve());

function show(ask: ClaudeAsk | null, waiting: "question" | "confirm" | null = null) {
  useAppStore.setState({
    claudeSessions: {
      s1: makeEntry({
        chat_session_id: "s1",
        waiting: waiting && { reason: waiting, detail: "Which one?", since_ms: 1 },
      }),
    },
  });
  const chat: ClaudeChatState = { ...EMPTY_CHAT, status: "ready", started: true, ask };
  act(() =>
    root.render(
      <ClaudeChatView
        sessionId="s1"
        workspaceId="w1"
        isRemote={false}
        chat={chat}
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

const card = () => box.querySelector<HTMLElement>('[role="group"][tabindex="-1"]');
const button = (name: string) =>
  [...box.querySelectorAll("button")].find((b) => (b.getAttribute("aria-label") ?? b.textContent)?.includes(name))!;
const input = () => box.querySelector<HTMLTextAreaElement>("[data-chat-input]")!;
const answers = () =>
  calls.invoke.mock.calls.filter(([c]) => c === "answer_claude_ask").map(([, a]) => a?.answer);
/** Time enough to have seen what appeared. */
const look = () => act(() => void vi.advanceTimersByTime(500));

/** A key as a web view handles it: Enter on a button also clicks it. */
async function press(key: string, more: KeyboardEventInit = {}) {
  await act(async () => {
    const target = document.activeElement!;
    const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...more });
    if (target.dispatchEvent(event) && key === "Enter" && target instanceof HTMLButtonElement) {
      target.click();
    }
  });
}
async function type(text: string) {
  await act(async () => {
    input().focus();
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(input(), text);
    input().dispatchEvent(new Event("input", { bubbles: true }));
  });
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["performance", "setTimeout", "clearTimeout"] });
  calls.invoke.mockReset().mockResolvedValue([]);
  onSend.mockClear();
  useAppStore.setState({ chatDrafts: {}, claudeSessions: {}, claudeAskProgress: {} });
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
  vi.useRealTimers();
});

describe("a card that appears", () => {
  it.each([
    ["a question", question],
    ["a plan", plan],
    ["a permission", permission],
  ])("is not answered by Enter: %s", async (_, ask) => {
    show(null);
    show(ask());
    expect(document.activeElement).toBe(card());
    await press("Enter");
    look();
    await press("Enter");
    expect(answers()).toEqual([]);
  });

  it("ignores keys and clicks at first, and a held Enter always", async () => {
    show(permission());
    await press("ArrowDown");
    expect(document.activeElement).toBe(card());
    await act(async () => button("Allow").click());
    expect(answers()).toEqual([]);
    look();
    button("Allow").focus();
    await press("Enter", { repeat: true });
    expect(answers()).toEqual([]);
    await press("Enter");
    expect(answers()).toEqual([{ type: "allow" }]);
  });

  it("leaves the keyboard with somebody who is writing", async () => {
    show(null);
    await type("Next, please");
    show(question());
    expect(document.activeElement).toBe(input());
    await press("Enter");
    expect(answers()).toEqual([]);
    expect(input().value).toBe("Next, please");
  });
});

describe("answering", () => {
  it("goes to a choice with the arrows, then Enter", async () => {
    show(question());
    look();
    await press("ArrowDown");
    await press("ArrowDown");
    await press("Enter");
    expect(answers()).toEqual([{ type: "answers", answers: { "Which database?": "Postgres" } }]);
  });

  it("takes the number of a choice, but not of Allow", async () => {
    show(question());
    look();
    await press("1");
    expect(answers()).toEqual([{ type: "answers", answers: { "Which database?": "SQLite" } }]);
    show(null);
    show({ ...permission(), id: "ask-2" });
    look();
    await press("1");
    await press("2");
    expect(answers()).toHaveLength(1);
  });

  it("asks one question after the other, each for itself", async () => {
    const [first] = question().questions;
    show(question({ questions: [first, { ...first, question: "Which port?" }] }));
    look();
    await press("1");
    expect(document.activeElement).toBe(card());
    await press("1");
    expect(box.textContent).toContain("Which port?");
    look();
    await press("2");
    await act(async () => button("Send answer").click());
    expect(answers()).toEqual([
      { type: "answers", answers: { "Which database?": "SQLite", "Which port?": "Postgres" } },
    ]);
  });

  it("says so when it failed, and goes away when another person was first", async () => {
    show(question());
    look();
    calls.invoke.mockRejectedValue("offline");
    await press("1");
    expect(card()?.textContent).toContain("Try again");
    calls.invoke.mockRejectedValue("ASK_OVER");
    await press("2");
    expect(card()).toBeNull();
  });
});

describe("several questions for several people", () => {
  const [first] = question().questions;
  const names = ["Which database?", "Which port?", "Which cache?"];
  const given = (at: number, answer = "SQLite", name = "Mai") => ({ question: at, answer, name, role: "BA", color: 1 });
  const three = (...answers: ReturnType<typeof given>[]) =>
    question({ questions: names.map((text) => ({ ...first, question: text })), given: answers });
  const title = () => card()!.querySelector("h3")!.textContent;
  const gives = () => calls.invoke.mock.calls.filter(([c]) => c === "give_claude_answer").map(([, a]) => a);

  it("goes on for everybody when one person answered", async () => {
    show(three());
    look();
    expect(title()).toBe("Which database?");
    show(three(given(0)));
    expect(title()).toBe("Which port?");
    expect(card()!.textContent).toContain("2 of 3");
    expect(card()!.textContent).toContain("Mai answered: SQLite");
    // A click that was meant for the question before.
    await act(async () => button("Postgres").click());
    expect(gives()).toEqual([]);
    show(null);
    expect(card()).toBeNull();
  });

  it("tells the others each answer at once, and Claude with the last one", async () => {
    show(three());
    look();
    await press("1");
    expect(gives()).toEqual([
      { chatSessionId: "s1", askId: "ask-1", question: 0, answer: "SQLite", change: false },
    ]);
    // It doesn't wait for the other machine.
    expect(title()).toBe("Which port?");
    show(three(given(0), given(1)));
    expect(title()).toBe("Which cache?");
    look();
    await press("2");
    expect(gives()).toHaveLength(1);
    await act(async () => button("Send answer").click());
    expect(gives().at(-1)).toMatchObject({ question: 2, answer: "Postgres", change: false });
    expect(button("Send answer").disabled).toBe(true);
    expect(answers()).toEqual([]);
  });

  it("takes a question that nobody answered, whatever comes after it", () => {
    show(three(given(0), given(2)));
    expect(title()).toBe("Which port?");
    expect(button("Send answer")).toBeTruthy();
  });

  it("goes back to an answer of somebody else, to read or to change it", async () => {
    show(three(given(0)));
    look();
    await act(async () => button("Back").click());
    expect(title()).toBe("Which database?");
    expect(button("SQLite").getAttribute("aria-pressed")).toBe("true");
    look();
    await act(async () => button("Next").click());
    expect(title()).toBe("Which port?");
    expect(gives()).toEqual([]);
    look();
    await act(async () => button("Back").click());
    look();
    await press("2");
    expect(gives()).toEqual([
      { chatSessionId: "s1", askId: "ask-1", question: 0, answer: "Postgres", change: true },
    ]);
    expect(title()).toBe("Which port?");
  });

  it("comes back to an answer that did not arrive", async () => {
    show(three());
    look();
    calls.invoke.mockRejectedValue("offline");
    await press("1");
    expect(title()).toBe("Which database?");
    expect(card()!.textContent).toContain("Try again");
    // Meanwhile somebody else had more luck.
    show(three(given(0)));
    expect(title()).toBe("Which port?");
  });

  it("gives own words as the answer to the question that shows", async () => {
    show(three(given(0)));
    look();
    await type("8080");
    await press("Enter");
    expect(gives().at(-1)).toMatchObject({ question: 1, answer: "8080" });
    expect(input().value).toBe("");
  });
});

describe("the message box meanwhile", () => {
  it("answers a question in own words, and says that it does", async () => {
    show(question());
    look();
    expect(input().placeholder).toBe("Choose above, or write your own answer");
    await type("MariaDB");
    expect(button("Send as your answer")).toBeTruthy();
    await press("Enter");
    expect(answers()).toEqual([{ type: "answers", answers: { "Which database?": "MariaDB" } }]);
    expect(onSend).not.toHaveBeenCalled();
    expect(input().value).toBe("");
  });

  it("gives the words back when they did not arrive", async () => {
    show(question());
    look();
    calls.invoke.mockRejectedValue("offline");
    await type("MariaDB");
    await press("Enter");
    expect(input().value).toBe("MariaDB");
  });

  it("sends what should change in a plan", async () => {
    show(plan());
    look();
    await type("Smaller steps");
    await press("Enter");
    expect(answers()).toEqual([{ type: "deny", message: "Smaller steps" }]);
  });

  it("names what else a plan would allow, and can't approve what isn't all there", async () => {
    const detail = JSON.stringify({ allowedPrompts: [{ tool: "Bash", prompt: "delete production data" }] });
    show({ ...plan(), detail });
    expect(card()!.textContent).toContain("without asking again");
    expect(card()!.textContent).toContain("Bash: delete production data");
    expect(button("Approve").disabled).toBe(false);
    show({ ...plan(), id: "cut", detail, cut: true });
    expect(button("Approve").disabled).toBe(true);
    expect(card()!.textContent).toContain("Answer it in the terminal");
  });

  it("waits while only yes or no, or only the terminal, can answer", async () => {
    show(permission());
    look();
    expect(input().placeholder).toBe("Allow or deny above first");
    await type("later");
    await press("Enter");
    show(null, "question");
    await press("Enter");
    look();
    look();
    expect(box.textContent).toContain("Claude is asking in the terminal");
    expect(box.textContent).toContain("Which one?");
    expect(answers()).toEqual([]);
    expect(onSend).not.toHaveBeenCalled();
    expect(input().value).toBe("later");
  });

  it("allows only what was read to its end", () => {
    const height = vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(900);
    show(permission());
    expect(button("Allow").disabled).toBe(true);
    const region = card()!.querySelector<HTMLElement>('[role="region"]')!;
    region.scrollTop = 900;
    act(() => void region.dispatchEvent(new Event("scroll", { bubbles: true })));
    expect(button("Allow").disabled).toBe(false);
    height.mockRestore();
  });

  it("does not allow what is only partly known", () => {
    show({ ...permission(), cut: true });
    expect(button("Allow").disabled).toBe(true);
    expect(button("Deny").disabled).toBe(false);
  });
});
