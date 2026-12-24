// @vitest-environment happy-dom
import { act, useLayoutEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useChatScroll, type ChatScroll, type PlaceKeeper } from "./useChatScroll";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** A page of 500 px on turns of the given heights, laid out by hand: the
 *  test environment has no layout of its own. */
const VIEW = 500;
let heights: Record<string, number>;
let scroll: ChatScroll;
let resized: () => void;
let box: HTMLElement;
let root: Root;
const nearStart = vi.fn();
let keeper: PlaceKeeper | undefined;

function List({ turns, newest }: { turns: string[]; newest: string }) {
  const own = useChatScroll(newest, nearStart, keeper);
  useLayoutEffect(() => {
    scroll = own;
  });
  return (
    <div ref={own.scrollerRef} onScroll={own.handleScroll}>
      <div ref={own.columnRef}>
        {turns.map((id) => (
          <div key={id} id={id} data-turn={id} />
        ))}
      </div>
    </div>
  );
}

const scroller = () => box.firstElementChild as HTMLElement;
const total = () => Object.values(heights).reduce((sum, h) => sum + h, 0);

function show(next: Record<string, number>, newest = Object.keys(next).at(-1)!) {
  heights = next;
  act(() => root.render(<List turns={Object.keys(next)} newest={newest} />));
  act(() => resized());
}
/** What a wheel does. */
function wheelTo(top: number) {
  act(() => {
    scroller().scrollTop = top;
    scroll.handleScroll();
  });
}
/** Where a turn is on the screen. */
const placeOf = (id: string) => box.querySelector(`#${id}`)!.getBoundingClientRect().top;

beforeEach(() => {
  nearStart.mockClear();
  keeper = undefined;
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: () => void) {
        resized = callback;
      }
      observe() {}
      disconnect() {}
    },
  );
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(VIEW);
  vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockImplementation(total);
  const tops = new WeakMap<Element, number>();
  vi.spyOn(HTMLElement.prototype, "scrollTop", "get").mockImplementation(function (this: Element) {
    return tops.get(this) ?? 0;
  });
  vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(function (this: Element, y) {
    tops.set(this, Math.max(0, Math.min(y, total() - VIEW)));
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const ids = Object.keys(heights);
    const at = ids.indexOf(this.id);
    if (at < 0) return new DOMRect(0, 0, 100, VIEW);
    const above = ids.slice(0, at).reduce((sum, id) => sum + heights[id], 0);
    return new DOMRect(0, above - scroller().scrollTop, 100, heights[this.id]);
  });
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("useChatScroll", () => {
  it("starts at the end and follows it", () => {
    show({ a: 900, b: 900 });
    expect(scroller().scrollTop).toBe(1300);
    show({ a: 900, b: 1000 }, "b2");
    expect(scroller().scrollTop).toBe(1400);
    expect(scroll.away).toBe("no");
  });

  it("stays where the person reads, and says that something is new", () => {
    show({ a: 900, b: 900 });
    wheelTo(600);
    expect(scroll.away).toBe("yes");
    show({ a: 900, b: 1500, c: 300 });
    expect(scroller().scrollTop).toBe(600);
    expect(scroll.away).toBe("new");
  });

  it("follows again at the end, by hand or by the button", () => {
    show({ a: 900, b: 900 });
    wheelTo(600);
    wheelTo(1290);
    expect(scroll.away).toBe("no");
    show({ a: 900, b: 1200 });
    expect(scroller().scrollTop).toBe(1600);
    wheelTo(100);
    act(() => scroll.toEnd());
    expect(scroller().scrollTop).toBe(1600);
    expect(scroll.away).toBe("no");
  });

  it("asks for older turns near the start, and doesn't jump when they come", () => {
    show({ a: 900, b: 900, c: 900 });
    expect(nearStart).not.toHaveBeenCalled();
    wheelTo(300);
    expect(nearStart).toHaveBeenCalled();
    const before = placeOf("a");
    show({ y: 700, z: 700, a: 900, b: 900, c: 900 }, "c");
    expect(placeOf("a")).toBe(before);
    expect(scroll.away).toBe("yes");
  });

  it("keeps its place when a turn above gets its real height", () => {
    show({ a: 900, b: 900, c: 900 });
    wheelTo(1000);
    const before = placeOf("b");
    show({ a: 1300, b: 900, c: 900 });
    expect(placeOf("b")).toBe(before);
  });

  it("holds what the person opened, also at the end", () => {
    show({ a: 900, b: 900 });
    const before = placeOf("b");
    act(() => scroll.hold(box.querySelector("#b")!));
    show({ a: 900, b: 1600 }, "b");
    expect(placeOf("b")).toBe(before);
  });
});

describe("coming back", () => {
  let kept: Parameters<PlaceKeeper["keep"]>;
  const keep: PlaceKeeper["keep"] = (...args) => {
    kept = args;
  };
  /** Leave the conversation and open it again, as another element. */
  const comeBack = (turns: Record<string, number>) => {
    act(() => root.unmount());
    root = createRoot(box);
    keeper = { before: { turn: kept[0], newest: kept[1] }, keep };
    heights = turns;
    act(() => root.render(<List turns={Object.keys(turns)} newest={Object.keys(turns).at(-1)!} />));
  };
  beforeEach(() => {
    keeper = { before: undefined, keep };
  });

  it("finds the turn that was read where it was, at once", () => {
    show({ a: 900, b: 900, c: 900 });
    wheelTo(1000);
    const before = placeOf("b");
    comeBack({ a: 900, b: 900, c: 900 });
    expect(placeOf("b")).toBe(before);
    expect(scroll.away).toBe("yes");
  });

  it("tells that something came meanwhile, also above", () => {
    show({ a: 900, b: 900, c: 900 });
    wheelTo(1000);
    const before = placeOf("b");
    comeBack({ older: 300, a: 900, b: 900, c: 900, d: 400 });
    expect(placeOf("b")).toBe(before);
    expect(scroll.away).toBe("new");
    act(() => resized());
    expect(placeOf("b")).toBe(before);
  });

  it("stays at the end when that is where the person was", () => {
    show({ a: 900, b: 900 });
    comeBack({ a: 900, b: 900, c: 900 });
    act(() => resized());
    expect(scroller().scrollTop).toBe(2700 - VIEW);
    expect(scroll.away).toBe("no");
  });
});
