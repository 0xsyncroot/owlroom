// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { RepoIcon } from "./RepoIcon";

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLElement;
let root: Root;

beforeEach(() => {
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

it("keeps the icon's room while the icons load, then shows it, or its name when there is none", async () => {
  act(() => root.render(<><RepoIcon icon="chart-area" size={16} /><RepoIcon icon="no-such-icon" /></>));
  const room = container.querySelectorAll("svg");
  expect([...room].map((s) => [s.getAttribute("width"), s.childElementCount])).toEqual([["16", 0], ["14", 0]]);
  expect(container.textContent).toBe("");

  await act(() => vi.waitFor(() => expect(container.textContent).toBe("no-such-icon"), 20_000));
  const [icon, ...others] = container.querySelectorAll("svg");
  expect(others).toEqual([]);
  expect(icon.getAttribute("width")).toBe("16");
  expect(icon.childElementCount).toBeGreaterThan(0);
}, 25_000);
