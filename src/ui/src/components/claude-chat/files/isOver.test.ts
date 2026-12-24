import { expect, it } from "vitest";
import { isOver } from "./isOver";

const box = (left: number, top: number, width: number, height: number) => ({ left, top, width, height });

it("finds the session under a drag, whatever the zoom", () => {
  // A 1000 × 500 window on a screen at 150 %, the session right of 250.
  const view = { width: 1500, height: 750 };
  const page = box(0, 0, 1000, 500);
  const session = box(250, 48, 500, 452);
  const at = (x: number, y: number) => isOver({ x, y }, view, 1.5, "windows", page, session);
  expect(at(380, 80)).toBe(true);
  expect(at(370, 80)).toBe(false);
  expect(at(1130, 80)).toBe(false);
  expect(at(380, 60)).toBe(false);

  // The page's own zoom of 125 % makes its boxes smaller, not the drag.
  const zoomed = box(0, 0, 800, 400);
  expect(isOver({ x: 380, y: 80 }, view, 1.5, "windows", zoomed, box(200, 38.4, 400, 361))).toBe(true);
  expect(isOver({ x: 370, y: 80 }, view, 1.5, "windows", zoomed, box(200, 38.4, 400, 361))).toBe(false);

  // Elsewhere the place comes in logical pixels.
  expect(isOver({ x: 260, y: 60 }, view, 1.5, "mac", page, session)).toBe(true);
  expect(isOver({ x: 240, y: 60 }, view, 1.5, "linux", page, session)).toBe(false);
});
