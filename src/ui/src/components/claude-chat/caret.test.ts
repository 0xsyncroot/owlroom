// @vitest-environment happy-dom
import { expect, it } from "vitest";
import { holdHeightWhileReplacing, scrollToShow, toFullLines } from "./caret";

const line = (n: number) => ({ top: n * 22, height: 22 });
/** Eight lines, the first of them `n`. */
const from = (n: number) => ({ top: n * 22, height: 176 });

it("stays where it is while the whole line is in sight", () => {
  expect(scrollToShow(line(0), from(0))).toBe(0);
  expect(scrollToShow(line(7), from(0))).toBe(0);
  expect(scrollToShow(line(12), from(5))).toBe(110);
});

it("goes just far enough up or down", () => {
  expect(scrollToShow(line(8), from(0))).toBe(22);
  expect(scrollToShow(line(49), from(0))).toBe(42 * 22);
  expect(scrollToShow(line(3), from(10))).toBe(66);
  expect(scrollToShow(line(0), from(42))).toBe(0);
});

it("shows a line that is only cut", () => {
  expect(scrollToShow(line(7), { top: 0, height: 170 })).toBe(22);
  expect(scrollToShow(line(2), { top: 50, height: 176 })).toBe(44);
});

it("moves on to full lines where the browser stopped short, and only there", () => {
  expect(toFullLines(1, 22)).toBe(0);
  expect(toFullLines(481, 22)).toBe(484);
  expect(toFullLines(495, 22)).toBe(495);
});

it("keeps the height of the field while the text in it is replaced", () => {
  const field = document.body.appendChild(document.createElement("textarea"));
  Object.defineProperty(field, "offsetHeight", { value: 176 });
  const stop = holdHeightWhileReplacing(field);
  field.value = "One word";
  field.setSelectionRange(3, 3);
  field.dispatchEvent(new Event("beforeinput"));
  expect(field.style.minHeight).toBe("");
  field.setSelectionRange(0, 8);
  field.dispatchEvent(new Event("beforeinput"));
  expect(field.style.minHeight).toBe("176px");
  field.dispatchEvent(new Event("input"));
  expect(field.style.minHeight).toBe("");
  stop();
  field.dispatchEvent(new Event("beforeinput"));
  expect(field.style.minHeight).toBe("");
  field.remove();
});
