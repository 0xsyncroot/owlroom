// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { installDropdownEscape } from "./dropdownEscape";

const press = (key: string) => {
  const seen = vi.fn();
  window.addEventListener("keydown", seen, true);
  window.dispatchEvent(new KeyboardEvent("keydown", { key, cancelable: true }));
  window.removeEventListener("keydown", seen, true);
  return seen.mock.calls.length > 0;
};

describe("Escape in a dropdown", () => {
  let remove = () => {};
  afterEach(() => {
    remove();
    vi.restoreAllMocks();
  });

  it("is only for the open list", () => {
    const find = vi.spyOn(document, "querySelector").mockReturnValue(document.createElement("select"));
    remove = installDropdownEscape();
    expect(press("Escape")).toBe(false);
    expect(press("Enter")).toBe(true);
    find.mockReturnValue(null);
    expect(press("Escape")).toBe(true);
  });

  it("goes on where the webview knows no open list", () => {
    vi.spyOn(document, "querySelector").mockImplementation(() => {
      throw new SyntaxError("unknown pseudo-class");
    });
    remove = installDropdownEscape();
    expect(press("Escape")).toBe(true);
  });
});
