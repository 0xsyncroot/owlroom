import { describe, expect, it } from "vitest";
import { fitScale, fitted, kept, zoomed } from "./pictureZoom";

const room = { width: 1000, height: 500 };
const large = { width: 4000, height: 1000 };

describe("the picture viewer", () => {
  it("fits large pictures and leaves small ones their size", () => {
    expect(fitScale(large, room)).toBe(0.25);
    expect(fitScale({ width: 20, height: 20 }, room)).toBe(1);
    expect(fitScale({ width: 0, height: 0 }, room)).toBe(1);
  });

  it("zooms around the pointer", () => {
    const at = { x: 200, y: 0 };
    const place = zoomed(fitted(large, room), 1, large, room, at);
    // The same point of the picture is under the pointer before and after.
    expect((at.x - place.x) / place.scale).toBe(at.x / 0.25);
  });

  it("doesn't get smaller than the window or huge", () => {
    expect(zoomed(fitted(large, room), 0.01, large, room)).toEqual(fitted(large, room));
    expect(zoomed(fitted(large, room), 100, large, room).scale).toBe(8);
  });

  it("can't be moved out of sight", () => {
    expect(kept({ scale: 1, x: 9000, y: -9000 }, large, room)).toEqual({ scale: 1, x: 1500, y: -250 });
    expect(kept({ scale: 0.25, x: 50, y: 50 }, large, room)).toEqual({ scale: 0.25, x: 0, y: 0 });
  });
});
