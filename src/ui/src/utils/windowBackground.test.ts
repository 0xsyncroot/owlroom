// @vitest-environment happy-dom

import { expect, it, vi } from "vitest";
import { hexOf, keepBackground } from "./windowBackground";

const save = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("../services/tauri/windowBackground", () => ({ setWindowBackground: save }));

it("keeps the colour of the theme, not the one from the last start", () => {
  document.documentElement.style.backgroundColor = "#1c1815";
  vi.spyOn(window, "getComputedStyle").mockImplementation(
    (of) =>
      ({
        backgroundColor: (of as HTMLElement).style.backgroundColor || "rgb(255, 248, 240)",
      }) as CSSStyleDeclaration,
  );
  keepBackground();
  expect(document.documentElement.style.backgroundColor).toBe("");
  expect(localStorage.getItem("owlroom.background")).toBe("#fff8f0");
  expect(save).toHaveBeenCalledWith("#fff8f0");
});

it("has no colour for what shines through", () => {
  expect(["rgb(28, 24, 21)", "rgba(0, 0, 0, 0)", "transparent"].map(hexOf)).toEqual([
    "#1c1815",
    null,
    null,
  ]);
});
