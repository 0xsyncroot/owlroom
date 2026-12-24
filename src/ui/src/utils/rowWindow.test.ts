import { describe, expect, it } from "vitest";
import { linesBetween, rowParts, type RowMetrics, type RowPart } from "./rowWindow";

const keys = Array.from({ length: 1000 }, (_, i) => `k${i}`);
const list: RowMetrics = { columns: 1, gap: 0, heights: new Map(), fallback: 50 };

/** Height of what is rendered, spaces included. */
function total(parts: RowPart[], m: RowMetrics): number {
  let sum = 0;
  let blocks = 0;
  for (const part of parts) {
    if (part.kind === "space") sum += part.height;
    else if (part.index % m.columns === 0) sum += m.heights.get(keys[part.index]) ?? m.fallback;
    else continue;
    blocks += 1;
  }
  return sum + (blocks - 1) * m.gap;
}

const items = (parts: RowPart[]) => parts.flatMap((p) => (p.kind === "item" ? [p.index] : []));

describe("linesBetween", () => {
  it("finds the lines that touch the visible part", () => {
    expect(linesBetween(keys, list, 500, 1000)).toEqual({ from: 10, to: 20 });
    expect(linesBetween(keys, list, -200, 120)).toEqual({ from: 0, to: 3 });
  });

  it("is empty for a list above or below the screen", () => {
    for (const [top, bottom] of [[-900, -100], [60_000, 61_000]]) {
      const { from, to } = linesBetween(keys, list, top, bottom);
      expect(from).toBe(to);
    }
  });

  it("goes by measured heights", () => {
    const m = { ...list, heights: new Map([["k0", 200]]) };
    expect(linesBetween(keys, m, 190, 240)).toEqual({ from: 0, to: 2 });
  });
});

describe("rowParts", () => {
  it("is as high as the whole list, wherever it stands", () => {
    for (const m of [list, { ...list, gap: 16 }, { ...list, gap: 16, columns: 3 }]) {
      const lines = Math.ceil(keys.length / m.columns);
      const height = lines * 50 + (lines - 1) * m.gap;
      for (const range of [{ from: 0, to: 0 }, { from: 0, to: 8 }, { from: 40, to: 60 }, { from: lines - 4, to: lines }]) {
        expect(total(rowParts(keys, m, range, []), m)).toBe(height);
      }
    }
  });

  it("keeps the focused row and does not render it twice", () => {
    const range = { from: 100, to: 104 };
    expect(items(rowParts(keys, list, range, ["k3", null]))).toEqual([3, 100, 101, 102, 103]);
    expect(items(rowParts(keys, list, range, ["k101"]))).toEqual([100, 101, 102, 103]);
    expect(items(rowParts(keys, list, range, ["gone"]))).toHaveLength(4);
    expect(total(rowParts(keys, list, range, ["k3"]), list)).toBe(50_000);
  });
});
