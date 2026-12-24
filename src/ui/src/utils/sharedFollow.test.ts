import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { sharedFollow } from "./sharedFollow";

const stop = vi.fn();
const start = vi.fn(() => stop);

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
});
afterEach(() => vi.useRealTimers());

describe("following something together", () => {
  it("starts with the first and stops with the last", () => {
    const follow = sharedFollow(start);
    const [one, two] = [follow("a"), follow("a")];
    expect(start).toHaveBeenCalledTimes(1);
    one();
    expect(stop).not.toHaveBeenCalled();
    two();
    expect(stop).toHaveBeenCalledTimes(1);
  });

  it("goes on for a while, so that a change of session doesn't start it over", () => {
    const follow = sharedFollow(start, 2000);
    follow("a")();
    vi.advanceTimersByTime(1900);
    const next = follow("a");
    vi.advanceTimersByTime(5000);
    expect(start).toHaveBeenCalledTimes(1);
    expect(stop).not.toHaveBeenCalled();
    next();
    vi.advanceTimersByTime(2000);
    expect(stop).toHaveBeenCalledTimes(1);
    follow("a");
    expect(start).toHaveBeenCalledTimes(2);
  });
});
