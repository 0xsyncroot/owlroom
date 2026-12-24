// Which rows of a long list exist. Pure: `useWindowedRows` measures.

export interface RowMetrics {
  /** Items next to each other: 1 in a list, more in a grid of cards. */
  columns: number;
  /** Space between lines. */
  gap: number;
  /** Measured height of a line, by the key of its first item. */
  heights: ReadonlyMap<string, number>;
  /** For lines nobody saw yet. */
  fallback: number;
}

/** A run of items, or the space that stands for the ones left out. */
export type RowPart =
  | { kind: "item"; index: number }
  /** `first` and `last` are the items it stands for. */
  | { kind: "space"; at: number; height: number; first: number; last: number };

function lineHeight(keys: readonly string[], line: number, m: RowMetrics): number {
  return m.heights.get(keys[line * m.columns]) ?? m.fallback;
}

/** The lines between `top` and `bottom`, in px from the start of the list.
 *  `from === to` when none is. */
export function linesBetween(
  keys: readonly string[],
  m: RowMetrics,
  top: number,
  bottom: number,
): { from: number; to: number } {
  const lines = Math.ceil(keys.length / m.columns);
  let y = 0;
  let from = 0;
  while (from < lines && y + lineHeight(keys, from, m) <= top) {
    y += lineHeight(keys, from, m) + m.gap;
    from += 1;
  }
  let to = from;
  while (to < lines && y < bottom) {
    y += lineHeight(keys, to, m) + m.gap;
    to += 1;
  }
  return { from, to };
}

/** What to render: lines `from` to `to`, the lines of the `kept` items, and
 *  one space for each run in between. */
export function rowParts(
  keys: readonly string[],
  m: RowMetrics,
  { from, to }: { from: number; to: number },
  kept: readonly (string | null | undefined)[],
): RowPart[] {
  const lines = Math.ceil(keys.length / m.columns);
  const keptLines = new Set<number>();
  for (const key of kept) {
    const index = key ? keys.indexOf(key) : -1;
    if (index >= 0) keptLines.add(Math.floor(index / m.columns));
  }
  const parts: RowPart[] = [];
  let space = 0;
  let spaceAt = 0;
  const endSpace = (line: number) => {
    // The list puts its own gap around the space.
    if (space > 0) {
      const last = Math.min(keys.length, line * m.columns) - 1;
      parts.push({ kind: "space", at: spaceAt, height: space - m.gap, first: spaceAt * m.columns, last });
    }
    space = 0;
  };
  for (let line = 0; line < lines; line += 1) {
    if ((line >= from && line < to) || keptLines.has(line)) {
      endSpace(line);
      const end = Math.min(keys.length, (line + 1) * m.columns);
      for (let index = line * m.columns; index < end; index += 1) parts.push({ kind: "item", index });
    } else {
      if (space === 0) spaceAt = line;
      space += lineHeight(keys, line, m) + m.gap;
    }
  }
  endSpace(lines);
  return parts;
}
