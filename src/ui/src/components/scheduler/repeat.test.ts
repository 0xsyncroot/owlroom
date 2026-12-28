import { describe, expect, it } from "vitest";
import { cronFromRepeat, repeatFromCron } from "./repeat";

describe("repeat", () => {
  it.each([
    ["*/15 * * * *", "minutes"],
    ["0 * * * *", "hours"],
    ["30 */2 * * *", "hours"],
    ["0 9 * * *", "daily"],
    ["45 17 * * 1-5", "weekdays"],
    ["0 9 * * 1", "weekly"],
    ["5 8 * * 0,3,6", "weekly"],
  ])("reads %s and writes the same again", (expr, kind) => {
    const repeat = repeatFromCron(expr);
    expect(repeat.kind).toBe(kind);
    expect(cronFromRepeat(repeat)).toBe(expr);
  });

  it("writes the same days in one way", () => {
    expect(cronFromRepeat(repeatFromCron("0 9 * * 1,2,3,4,5"))).toBe("0 9 * * 1-5");
    expect(cronFromRepeat(repeatFromCron("0 9 * * 5-7"))).toBe("0 9 * * 0,5,6");
    expect(cronFromRepeat(repeatFromCron("0 9 * * 0-6"))).toBe("0 9 * * *");
  });

  it.each(["", "every day", "* * * * *", "*/7 * * * *", "0 9 1 * *", "0 9,18 * * *", "0 99 * * *", "0 */5 * * *", "0 9 * * 5-1"])(
    "keeps %j as it was written",
    (expr) => {
      const repeat = repeatFromCron(expr);
      expect(repeat.kind).toBe("custom");
      expect(cronFromRepeat(repeat)).toBe(expr);
    },
  );

  it("has no expression while the time is being typed", () => {
    expect(cronFromRepeat({ ...repeatFromCron("0 9 * * *"), time: "" })).toBe("");
  });
});
