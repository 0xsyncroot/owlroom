// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RefObject } from "react";
import { actUi, cleanupUi, renderUi } from "../components/ui/test-render";
import { ROW_SPACE, useWindowedRows, wantRow } from "./useWindowedRows";

const ROW = 50;
const PANE = 500;
const names = Array.from({ length: 1000 }, (_, i) => `row-${i}`);
const same = (name: string) => name;

function Rows() {
  const rows = useWindowedRows({ items: names, keyOf: same, estimate: 40, spaceAs: "li" });
  return (
    <ul ref={rows.ref as RefObject<HTMLUListElement | null>} onFocus={rows.onFocus}>
      {rows.children((name) => (
        <li key={name} data-row>
          <button type="button">{name}</button>
        </li>
      ))}
    </ul>
  );
}

function List() {
  return (
    <div data-pane style={{ overflowY: "auto" }}>
      <Rows />
    </div>
  );
}

// happy-dom has no layout: every row is ROW high, a space as high as it says.
let scrollTop = 0;
beforeEach(() => {
  scrollTop = 0;
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this.dataset.pane !== undefined) return new DOMRect(0, 0, 300, PANE);
    if (this.tagName === "UL") return new DOMRect(0, -scrollTop, 300, names.length * ROW);
    return new DOMRect(0, 0, 300, this.dataset.row !== undefined ? ROW : parseFloat(this.style.height));
  });
});
afterEach(async () => {
  await cleanupUi();
  vi.restoreAllMocks();
});

const shown = (root: ParentNode) => [...root.querySelectorAll("[data-row]")].map((r) => r.textContent);
const scrollTo = (root: ParentNode, top: number) =>
  actUi(() => {
    scrollTop = top;
    root.querySelector("[data-pane]")!.dispatchEvent(new Event("scroll"));
  });

describe("useWindowedRows", () => {
  it("has only the rows on screen, and others after scrolling", async () => {
    const { container } = await renderUi(<List />);
    expect(shown(container)[0]).toBe("row-0");
    expect(shown(container).length).toBeLessThan(30);

    await scrollTo(container, 500 * ROW);
    expect(shown(container)).toContain("row-500");
    expect(shown(container)).toContain("row-509");
    expect(shown(container)).not.toContain("row-0");
    expect(shown(container).length).toBeLessThan(40);
  });

  it("keeps the height of the whole list and tells screen readers its size", async () => {
    const { container } = await renderUi(<List />);
    await scrollTo(container, 500 * ROW);
    const spaces = [...container.querySelectorAll<HTMLElement>('li[role="presentation"]')];
    const height = spaces.reduce((sum, s) => sum + parseFloat(s.style.height), 0);
    expect(height + shown(container).length * ROW).toBe(names.length * ROW);
    const row = [...container.querySelectorAll("[data-row]")].find((r) => r.textContent === "row-500")!;
    expect([row.getAttribute("aria-posinset"), row.getAttribute("aria-setsize")]).toEqual(["501", "1000"]);
  });

  it("never drops the row with the keyboard focus", async () => {
    const { container } = await renderUi(<List />);
    const button = container.querySelector<HTMLButtonElement>("[data-row] button")!;
    await actUi(() => button.focus());
    await scrollTo(container, 700 * ROW);
    expect(document.activeElement).toBe(button);
    expect(shown(container)[0]).toBe("row-0");
    expect(shown(container)).toContain("row-700");
  });

  it("has no rows for a group that scrolls by itself, until that is in sight", async () => {
    let groupTop = 3000;
    const rect = vi.mocked(HTMLElement.prototype.getBoundingClientRect);
    const others = rect.getMockImplementation()!;
    rect.mockImplementation(function (this: HTMLElement) {
      if (this.dataset.group !== undefined) return new DOMRect(0, groupTop, 300, 200);
      if (this.tagName === "UL") return new DOMRect(0, groupTop - scrollTop, 300, names.length * ROW);
      return others.call(this);
    });
    const { container } = await renderUi(
      <div data-pane style={{ overflowY: "auto" }}>
        <div data-group style={{ overflowY: "auto" }}>
          <Rows />
        </div>
      </div>,
    );
    expect(shown(container)).toEqual([]);
    groupTop = 100;
    await scrollTo(container, 0);
    expect(shown(container)[0]).toBe("row-0");
    expect(shown(container).length).toBeLessThan(20);
    await actUi(() => {
      scrollTop = 500 * ROW;
      container.querySelector("[data-group]")!.dispatchEvent(new Event("scroll"));
    });
    expect(shown(container)).toContain("row-503");
    expect(shown(container)).not.toContain("row-0");
  });

  it("makes the row next to a space when it is wanted", async () => {
    const { container } = await renderUi(<List />);
    const last = Number(shown(container).at(-1)!.slice(4));
    await actUi(() => wantRow(container.querySelector(ROW_SPACE)!, "first"));
    expect(shown(container)).toContain(`row-${last + 1}`);
    await actUi(() => wantRow([...container.querySelectorAll(ROW_SPACE)].at(-1)!, "last"));
    expect(shown(container).at(-1)).toBe("row-999");
  });
});
