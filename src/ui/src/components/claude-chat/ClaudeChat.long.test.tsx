// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import { makeEntry } from "../claude-session/testing";
import { EMPTY_CHAT, shownChat, type ClaudeChatState, type ShownChat } from "./chatState";
import { ClaudeChat } from "./ClaudeChat";
import { prompt, text } from "./testing";

// The test environment has no layout: turns of 100 px one below the other in
// a page of 500 px.
const VIEW = 500;
const TURN = 100;
const TURNS = 1000;

const conversation = (turns = TURNS): ClaudeChatEntry[] =>
  Array.from({ length: turns }, (_, i) => [prompt(`p${i}`), text(`a${i}`)]).flat();

let box: HTMLElement;
let root: Root;
let resized: (() => void)[];
const scroller = () => box.querySelector<HTMLElement>('[role="log"]')!;
const column = () => scroller().querySelector("[data-turn], [data-turn-space]")!.parentElement!;
const drawn = () => Array.from(box.querySelectorAll<HTMLElement>("[data-turn]"), (e) => e.dataset.turn);
const turn = (id: string) => box.querySelector<HTMLElement>(`[data-turn="${id}"]`);

function heightOf(element: Element): number {
  const { turn, turnSpace } = (element as HTMLElement).dataset;
  if (turn) return TURN;
  return turnSpace === undefined ? 0 : parseFloat((element as HTMLElement).style.height);
}
const total = () =>
  box.querySelector("[data-turn]")
    ? Array.from(column().children).reduce((sum, child) => sum + heightOf(child), 0)
    : 0;

function rectOf(element: HTMLElement): DOMRect {
  const child = element.closest("[data-turn], [data-turn-space]");
  if (!child) {
    const inScroller = element !== scroller() && scroller().contains(element);
    return new DOMRect(0, inScroller ? -scroller().scrollTop : 0, 800, VIEW);
  }
  let top = -scroller().scrollTop;
  for (let e = child.previousElementSibling; e; e = e.previousElementSibling) top += heightOf(e);
  return new DOMRect(0, top, 800, heightOf(child));
}

let shown: ShownChat | null;
/** As `useClaudeChat` gives it, from what is in the store. */
function show(chat: Partial<ClaudeChatState>) {
  const now: ClaudeChatState = { ...EMPTY_CHAT, status: "ready", started: true, ...chat };
  act(() => {
    useAppStore.setState((s) => ({ claudeChats: { ...s.claudeChats, s1: now } }));
    shown = shownChat(shown, now);
    root.render(
      <ClaudeChat sessionId="s1" workspaceId="w1" chat={shown} onReload={() => {}}>
        <textarea />
      </ClaudeChat>,
    );
  });
  act(() => resized.forEach((tell) => tell()));
}
/** What a wheel does. */
function wheelTo(top: number) {
  act(() => {
    scroller().scrollTop = top;
    scroller().dispatchEvent(new Event("scroll"));
  });
}
/** The browser tells of every scrolling, also what the page does itself. */
function askFor(entryId: string) {
  act(() => useAppStore.getState().askForClaudePlace({ sessionId: "s1", entryId }));
  act(() => void scroller().dispatchEvent(new Event("scroll")));
}
function mount() {
  shown = null;
  resized = [];
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
}
function leave() {
  act(() => root.unmount());
  box.remove();
}

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(tell: () => void) {
        resized.push(tell);
      }
      observe() {}
      disconnect() {}
    },
  );
  const tops = new WeakMap<Element, number>();
  const proto = HTMLElement.prototype;
  vi.spyOn(proto, "clientHeight", "get").mockReturnValue(VIEW);
  vi.spyOn(proto, "clientWidth", "get").mockReturnValue(800);
  vi.spyOn(proto, "scrollHeight", "get").mockImplementation(total);
  vi.spyOn(proto, "scrollTop", "get").mockImplementation(function (this: Element) {
    return tops.get(this) ?? 0;
  });
  vi.spyOn(proto, "scrollTop", "set").mockImplementation(function (this: Element, y) {
    tops.set(this, Math.max(0, Math.min(y, total() - VIEW)));
  });
  vi.spyOn(proto, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    return rectOf(this);
  });
  useAppStore.setState({
    claudeSessions: { s1: makeEntry({ chat_session_id: "s1" }) },
    claudePlaces: {},
    claudePlaceAsked: null,
    claudeChats: {},
    claudePendingPrompts: {},
  });
  mount();
});
afterEach(() => {
  leave();
  document.getSelection()?.removeAllRanges();
  vi.restoreAllMocks();
});

const press = (target: Element, key: string) =>
  act(() => {
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key, ctrlKey: true, bubbles: true, cancelable: true }),
    );
  });

describe("a conversation of 2,000 entries", () => {
  it("draws the turns near the end, and has the height of all of them", () => {
    show({ entries: conversation() });
    expect(drawn().at(-1)).toBe(`p${TURNS - 1}`);
    expect(drawn().length).toBeLessThan(40);
    expect(scroller().scrollTop).toBe(total() - VIEW);
  });

  it("follows the end when something comes", () => {
    show({ entries: conversation() });
    show({ entries: conversation(TURNS + 3) });
    expect(drawn().at(-1)).toBe(`p${TURNS + 2}`);
    expect(scroller().scrollTop).toBe(total() - VIEW);
  });

  it("goes to the end when the person sends something, not when Claude does", () => {
    show({ entries: conversation() });
    wheelTo(total() / 2);
    const away = () => total() - VIEW - scroller().scrollTop;
    show({ entries: conversation(TURNS + 1) });
    expect(away()).toBeGreaterThan(1000);
    act(() =>
      useAppStore.setState({
        claudePendingPrompts: { s1: [{ id: "m1", text: "hi", after: `a${TURNS}` }] },
      }),
    );
    expect(away()).toBe(0);
    expect(drawn().at(-1)).toBe(`p${TURNS}`);
  });

  it("has turns wherever the person goes, and leaves what they read in its place", () => {
    show({ entries: conversation() });
    for (let top = scroller().scrollTop - 400; top > total() - 12_000; top -= 400) {
      wheelTo(top);
      const inSight = Array.from(column().children).filter((e) => {
        const { top, bottom } = rectOf(e as HTMLElement);
        return bottom > 0 && top < VIEW;
      });
      expect(inSight.every((e) => (e as HTMLElement).dataset.turn)).toBe(true);
      expect(drawn().length).toBeLessThan(70);
    }
    const [reading] = drawn().filter((id) => rectOf(turn(id!)!).bottom > 0);
    const before = rectOf(turn(reading!)!).top;
    show({ entries: conversation(TURNS + 1) });
    expect(rectOf(turn(reading!)!).top).toBe(before);
  });

  it("draws the place after a jump into what wasn't drawn", () => {
    show({ entries: conversation() });
    wheelTo(total() / 2);
    expect(drawn().some((id) => rectOf(turn(id!)!).top >= 0 && rectOf(turn(id!)!).top < VIEW)).toBe(true);
    wheelTo(0);
    expect(turn("p0")).not.toBeNull();
    expect(drawn().length).toBeLessThan(40);
  });

  it("goes to an entry that somebody asks for", () => {
    show({ entries: conversation() });
    askFor("a300");
    expect(rectOf(turn("p300")!).top).toBe(24);
    expect(useAppStore.getState().claudePlaceAsked).toBeNull();
    // What is around it, too.
    expect(turn("p302")).not.toBeNull();
  });

  it.each(["at once", "after the conversation is loaded"])("is back at the same place %s", (when) => {
    show({ entries: conversation() });
    askFor("p300");
    wheelTo(scroller().scrollTop - 30);
    const before = rectOf(turn("p300")!).top;
    leave();
    mount();
    if (when !== "at once") show({ entries: [], status: "loading" });
    show({ entries: conversation() });
    expect(rectOf(turn("p300")!).top).toBe(before);
    expect(drawn().length).toBeLessThan(40);
  });

  it("keeps the place of somebody who leaves before the conversation is loaded", () => {
    const place = { turn: { id: "p300", top: 40 }, newest: "x" };
    act(() => useAppStore.getState().updateClaudePlace("s1", place));
    show({ entries: [], status: "loading" });
    leave();
    expect(useAppStore.getState().claudePlaces.s1).toMatchObject(place);
    mount();
  });

  it("keeps a turn with the focus and the turns of a selection", () => {
    show({ entries: conversation() });
    const button = turn("p998")!.querySelector("button")!;
    button.focus();
    wheelTo(total() / 2);
    expect(turn("p998")).not.toBeNull();
    expect(document.activeElement).toBe(button);

    const [first] = drawn();
    const words = turn(first!)!;
    document.getSelection()!.setBaseAndExtent(words, 0, words, 1);
    wheelTo(scroller().scrollTop + 8000);
    expect(turn(first!)).toBe(words);
  });

  it("copies all of it after Ctrl+A, not only what is drawn", () => {
    show({ entries: conversation() });
    press(scroller(), "a");
    wheelTo(total() / 2);
    expect(document.getSelection()!.containsNode(column())).toBe(true);
    const setData = vi.fn();
    const copy = new Event("copy", { bubbles: true, cancelable: true });
    Object.assign(copy, { clipboardData: { setData } });
    act(() => void turn(drawn()[0]!)!.dispatchEvent(copy));
    expect(copy.defaultPrevented).toBe(true);
    const [type, words] = setData.mock.calls[0];
    expect(type).toBe("text/plain");
    expect(words.split("\n\n")).toEqual(conversation().map((e) => e.id));
  });

  it("leaves copying a part of it to the browser", () => {
    show({ entries: conversation() });
    const words = turn("p998")!;
    document.getSelection()!.setBaseAndExtent(words, 0, words, 1);
    const copy = new Event("copy", { bubbles: true, cancelable: true });
    act(() => void words.dispatchEvent(copy));
    expect(copy.defaultPrevented).toBe(false);
  });
});

it("changes nothing but its own text while Claude writes", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
  try {
    const entries = conversation();
    const live = (words: string, seq: number) => show({ entries, seq, live: { message_id: "m", text: words } });
    live("First.\n\nSec", 1);
    const before = shown;
    const writing = Array.from(column().children).at(-1)!;
    expect(writing.textContent).toContain("Sec");
    const first = Array.from(writing.querySelectorAll("p")).at(0);

    const outside: Node[] = [];
    const seen = new MutationObserver((records) =>
      outside.push(...records.map((r) => r.target).filter((node) => !writing.contains(node))),
    );
    seen.observe(box, { subtree: true, childList: true, characterData: true, attributes: true });
    live("First.\n\nSecond", 2);
    act(() => vi.advanceTimersByTime(200));
    outside.push(...seen.takeRecords().map((r) => r.target).filter((node) => !writing.contains(node)));
    seen.disconnect();

    expect(shown).toBe(before);
    expect(writing.textContent).toContain("Second");
    expect(writing.querySelector("p")).toBe(first);
    expect(outside).toEqual([]);
  } finally {
    vi.useRealTimers();
  }
});
