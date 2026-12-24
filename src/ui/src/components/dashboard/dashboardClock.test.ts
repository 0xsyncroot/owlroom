import { describe, expect, it } from "vitest";
import { durationText } from "./dashboardClock";

const S = 1000;
const MIN = 60 * S;
const H = 60 * MIN;

describe("durationText", () => {
  it.each([
    [0, true, "0s"],
    [42 * S, true, "42s"],
    [42 * S, false, null],
    [59 * MIN + 59 * S, true, "59m"],
    [2 * H, false, "2h"],
    [2 * H + 5 * MIN, false, "2h 5m"],
    [75 * H, false, "3d"],
    // A clock that runs behind the host's.
    [-5 * S, true, "0s"],
  ])("%d ms, seconds %s: %s", (ms, seconds, text) => {
    expect(durationText(ms, seconds)).toBe(text);
  });
});
