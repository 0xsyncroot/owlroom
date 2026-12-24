import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { flushSync } from "react-dom";
import { linesBetween, rowParts, type RowMetrics } from "../utils/rowWindow";

/** Rows on the first render, before anything can be measured. */
export const FIRST_ROWS = 40;
/** Rendered above and below the visible part, in px. */
const MARGIN_PX = 300;
/** The rendered part moves this many lines at a time, not on every line. */
const STEP = 4;

interface View extends RowMetrics {
  from: number;
  to: number;
  width: number;
}

export interface WindowedRowsOptions<T> {
  items: readonly T[];
  keyOf: (item: T) => string;
  /** Height of a line until one was measured. */
  estimate: number;
  /** Rows of lists above this one on the same page. */
  rowsAbove?: number;
  /** Items that must exist wherever they are, like one that is being named. */
  keep?: string | null | readonly (string | null | undefined)[];
  /** What stands for the rows left out: `li` in a list. */
  spaceAs: "li" | "div";
}

export interface WindowedRows<T> {
  /** For the element whose children are the rows. */
  ref: RefObject<HTMLElement | null>;
  onFocus: (event: FocusEvent) => void;
  /** Its children. `render` returns one element with the item's key. */
  children: (render: (item: T) => ReactNode) => ReactNode;
}

/** Everything it scrolls in: a group with its own limit may be in a list. */
function scrollersOf(element: HTMLElement): HTMLElement[] {
  const found: HTMLElement[] = [];
  for (let e = element.parentElement; e; e = e.parentElement) {
    if (/auto|scroll/.test(getComputedStyle(e).overflowY)) found.push(e);
  }
  return found;
}

type Update = (rowsToo: boolean) => void;

/** Every group of a list is windowed on its own; they share what they watch. */
const watched = new WeakMap<HTMLElement, { lists: Set<Update>; sizes: ResizeObserver; stop: () => void }>();

function watch(scroller: HTMLElement, update: Update): () => void {
  let pane = watched.get(scroller);
  if (!pane) {
    const lists = new Set<Update>();
    const tell = (rowsToo: boolean) => lists.forEach((list) => list(rowsToo));
    const onScroll = () => tell(false);
    // A list moves when something above it grows.
    const sizes = new ResizeObserver(() => tell(true));
    scroller.addEventListener("scroll", onScroll, { passive: true });
    const stop = () => {
      scroller.removeEventListener("scroll", onScroll);
      sizes.disconnect();
      watched.delete(scroller);
    };
    pane = { lists, sizes, stop };
    watched.set(scroller, pane);
  }
  const { lists, sizes, stop } = pane;
  lists.add(update);
  sizes.observe(scroller);
  for (const child of scroller.children) sizes.observe(child);
  return () => {
    lists.delete(update);
    if (lists.size === 0) stop();
  };
}

const WANTED = "row-wanted";

/** Marks what stands for rows that don't exist. */
export const ROW_SPACE = "[data-row-space]";

/** Let the first or the last row that `space` stands for exist, at once. */
export function wantRow(space: Element, which: "first" | "last"): void {
  flushSync(() => space.dispatchEvent(new CustomEvent(WANTED, { bubbles: true, detail: which })));
}

/** Heights, columns and gap of what is rendered now. */
function measureRows(list: HTMLElement, view: View): View {
  const style = getComputedStyle(list);
  const columns =
    style.display === "grid" ? Math.max(1, style.gridTemplateColumns.split(" ").length) : 1;
  const gap = parseFloat(style.rowGap) || 0;
  const width = list.clientWidth;
  // Rows wrap differently in another width.
  const same = width === view.width && columns === view.columns;
  const heights = new Map(same ? view.heights : []);
  let changed = !same || gap !== view.gap;
  for (const child of list.children) {
    const key = (child as HTMLElement).dataset.rowStart;
    if (key === undefined) continue;
    const { height } = child.getBoundingClientRect();
    if (height > 0 && heights.get(key) !== height) {
      heights.set(key, height);
      changed = true;
    }
  }
  if (!changed) return view;
  let sum = 0;
  for (const height of heights.values()) sum += height;
  const fallback = heights.size > 0 ? sum / heights.size : view.fallback;
  return { ...view, columns, gap, width, heights, fallback };
}

/**
 * Only the rows on screen exist, however long the list is. Rows may have
 * different heights. The row with the keyboard focus stays, so that
 * scrolling with a wheel doesn't lose it.
 */
export function useWindowedRows<T>({
  items,
  keyOf,
  estimate,
  rowsAbove = 0,
  keep = null,
  spaceAs: Space,
}: WindowedRowsOptions<T>): WindowedRows<T> {
  const ref = useRef<HTMLElement>(null);
  const keys = useMemo(() => items.map(keyOf), [items, keyOf]);
  const [focused, setFocused] = useState<string | null>(null);
  const [wanted, setWanted] = useState<string | null>(null);
  // As text, so that a new array with the same keys changes nothing.
  const kept = [keep].flat().filter(Boolean).join("\n");
  const [view, setView] = useState<View>(() => ({
    from: 0,
    to: Math.max(0, FIRST_ROWS - rowsAbove),
    columns: 1,
    gap: 0,
    width: 0,
    heights: new Map(),
    fallback: estimate,
  }));
  const viewRef = useRef(view);
  const scrollersRef = useRef<HTMLElement[] | null>(null);
  const parts = useMemo(
    () => rowParts(keys, view, view, [focused, wanted, ...kept.split("\n")]),
    [keys, view, kept, focused, wanted],
  );

  const update = useCallback(
    (rowsToo: boolean) => {
      const list = ref.current;
      if (!list) return;
      const box = list.getBoundingClientRect();
      const pane = { top: 0, bottom: window.innerHeight };
      for (const [i, scroller] of (scrollersRef.current ?? []).entries()) {
        const { top, bottom } = scroller.getBoundingClientRect();
        // Not laid out: nothing to go by.
        if (bottom <= top) return;
        pane.top = i === 0 ? top : Math.max(pane.top, top);
        pane.bottom = i === 0 ? bottom : Math.min(pane.bottom, bottom);
      }
      if (box.width === 0) return;
      const old = viewRef.current;
      const next = rowsToo ? measureRows(list, old) : old;
      const seen = linesBetween(
        keys,
        next,
        pane.top - box.top - MARGIN_PX,
        pane.bottom - box.top + MARGIN_PX,
      );
      const none = seen.from === seen.to;
      const from = none ? 0 : Math.floor(seen.from / STEP) * STEP;
      const to = none ? 0 : Math.ceil(seen.to / STEP) * STEP;
      if (next === old && from === old.from && to === old.to) return;
      viewRef.current = { ...next, from, to };
      setView(viewRef.current);
    },
    [keys],
  );
  const updateRef = useRef(update);

  // Before the browser paints, so that a list never shows a hole.
  useLayoutEffect(() => {
    updateRef.current = update;
    const list = ref.current;
    if (!list) return;
    scrollersRef.current ??= scrollersOf(list);
    let place = 0;
    for (const child of list.children) {
      const part = parts[place];
      place += 1;
      if (part?.kind !== "item") continue;
      const index = String(part.index + 1);
      const { dataset } = child as HTMLElement;
      if (part.index % view.columns === 0) dataset.rowStart = keys[part.index];
      else delete dataset.rowStart;
      dataset.rowKey = keys[part.index];
      const row = Space === "li" ? child : child.querySelector('[role="treeitem"]');
      if (!row) continue;
      // A screen reader still counts the whole list.
      if (row.getAttribute("aria-posinset") !== index) row.setAttribute("aria-posinset", index);
      const size = String(keys.length);
      if (row.getAttribute("aria-setsize") !== size) row.setAttribute("aria-setsize", size);
    }
    update(true);
  }, [update, parts, keys, view.columns, Space]);

  useEffect(() => {
    const stops = (scrollersRef.current ?? []).map((scroller) =>
      watch(scroller, (rowsToo) => updateRef.current(rowsToo)),
    );
    return () => stops.forEach((stop) => stop());
  }, []);

  useEffect(() => {
    const list = ref.current;
    const onWanted = (event: Event) => {
      const space = event.target as HTMLElement;
      // A row may hold a list of its own.
      if (space.parentElement !== list) return;
      const [first, last] = (space.dataset.rowSpace ?? "").split("-");
      setWanted(keys[Number((event as CustomEvent).detail === "first" ? first : last)] ?? null);
    };
    list?.addEventListener(WANTED, onWanted);
    return () => list?.removeEventListener(WANTED, onWanted);
  }, [keys]);

  const onFocus = useCallback((event: FocusEvent) => {
    let row: HTMLElement | null = event.target as HTMLElement;
    while (row && row.parentElement !== ref.current) row = row.parentElement;
    if (row?.dataset.rowKey) setFocused(row.dataset.rowKey);
  }, []);

  return {
    ref,
    onFocus,
    children: (render) =>
      parts.map((part) =>
        part.kind === "item" ? (
          render(items[part.index])
        ) : (
          <Space
            key={`space:${part.at}`}
            role="presentation"
            aria-hidden
            data-row-space={`${part.first}-${part.last}`}
            style={{ height: part.height, gridColumn: "1 / -1" }}
          />
        ),
      ),
  };
}
