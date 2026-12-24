// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { subscribeSecond } from "./useNow";

let visibility: DocumentVisibilityState = "visible";

function show(state: DocumentVisibilityState) {
  visibility = state;
  document.dispatchEvent(new Event("visibilitychange"));
}

describe("subscribeSecond", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.spyOn(document, "visibilityState", "get").mockImplementation(() => visibility);
  });
  afterEach(() => {
    visibility = "visible";
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("shares one timer and stops it with the last listener", () => {
    const [a, b] = [vi.fn(), vi.fn()];
    const stops = [subscribeSecond(a), subscribeSecond(b)];
    expect(vi.getTimerCount()).toBe(1);
    vi.advanceTimersByTime(1000);
    expect([a, b].map((f) => f.mock.calls.length)).toEqual([1, 1]);
    for (const stop of stops) stop();
    expect(vi.getTimerCount()).toBe(0);
    show("visible");
    expect(vi.getTimerCount()).toBe(0);
  });

  it("stops while the window is hidden and catches up when it shows", () => {
    const listener = vi.fn();
    const stop = subscribeSecond(listener);
    show("hidden");
    vi.advanceTimersByTime(5000);
    expect(listener).not.toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);
    show("visible");
    expect(listener).toHaveBeenCalledTimes(1);
    stop();
  });
});
