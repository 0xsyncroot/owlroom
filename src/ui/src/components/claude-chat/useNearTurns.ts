import { useCallback, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { linesBetween, rowParts, type RowMetrics, type RowPart } from "../../utils/rowWindow";
import type { Turn } from "./turns";

/** Turns on the first render, before anything can be measured. */
export const FIRST_TURNS = 12;
/** Height of a turn that nobody saw yet, in px. */
const UNSEEN = 240;
/** Above and below the visible part, in px: more is drawn when there is less
 *  than `NEAR`, then up to `DRAWN`, and turns go when they are past `FAR`. */
const NEAR = 600;
const DRAWN = 1200;
const FAR = 2400;

/** Marks what stands for turns that don't exist. */
export const TURN_SPACE = "[data-turn-space]";

interface Drawn {
  from: string;
  /** The last one; null for the end, whatever comes there. */
  to: string | null;
  /** Of the turns that are gone, as they were. */
  heights: ReadonlyMap<string, number>;
  /** Others that must not go, see `mustStay`. */
  kept: readonly string[];
}

export interface Look {
  /** The person is at the end: that part is drawn whatever shows now. */
  atEnd: boolean;
  /** Draw before this returns. Not from an effect. */
  now: boolean;
}

export interface NearTurns {
  /** The turns to draw and the space that stands for the others. */
  parts: RowPart[];
  /** Draw other turns if the ones in sight ask for it. */
  look: (scroller: HTMLElement, column: HTMLElement, how: Look) => boolean;
}

const idOf = (node: Node | null): string | undefined => {
  const element = node instanceof Element ? node : node?.parentElement;
  return element?.closest<HTMLElement>("[data-turn]")?.dataset.turn;
};

/** Turns with something that would be lost with them: the keyboard focus, a
 *  long piece of code that the person opened. */
function mustStay(column: HTMLElement): string[] {
  const inside = column.contains(document.activeElement) ? [document.activeElement] : [];
  const opened = column.querySelectorAll(
    '[data-code-block-collapsible="true"][data-code-block-collapsed="false"]',
  );
  return [...inside, ...opened].flatMap((element) => idOf(element) ?? []);
}

/** The turns where a selection begins and ends. It breaks when they go, and
 *  copying it needs everything in between. */
function selectedTurns(column: HTMLElement, keys: readonly string[]): number[] {
  const selection = document.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return [];
  const { startContainer, endContainer } = selection.getRangeAt(0);
  // All of it, by Ctrl+A.
  if (!column.contains(startContainer) && !column.contains(endContainer)) return [];
  return [startContainer, endContainer].map((node, i) => {
    const at = keys.indexOf(idOf(node) ?? "");
    return at >= 0 ? at : i === 0 ? 0 : keys.length - 1;
  });
}

/**
 * Of a long conversation only the turns near the visible part exist. A turn
 * that goes leaves space of the height it had. `useChatScroll` calls `look`
 * and keeps in place what is read.
 *
 * `place` is the turn to begin with, the end when there is none; `asked` one
 * that must exist wherever it is.
 */
export function useNearTurns(
  turns: readonly Turn[],
  place: string | null,
  asked: string | null,
): NearTurns {
  const keys = useMemo(() => turns.map((turn) => turn.id), [turns]);
  const [drawn, setDrawn] = useState<Drawn | null>(null);
  // Stays, or it would go before the person is there.
  const [lastAsked, setLastAsked] = useState(asked);
  if (asked && asked !== lastAsked) setLastAsked(asked);

  const range = useMemo(() => {
    const from = drawn ? keys.indexOf(drawn.from) : -1;
    const to = drawn?.to == null ? keys.length : keys.indexOf(drawn.to) + 1;
    if (from >= 0 && to > from) return { from, to };
    const at = place === null ? -1 : keys.indexOf(place);
    if (at < 0) return { from: Math.max(0, keys.length - FIRST_TURNS), to: keys.length };
    return { from: Math.max(0, at - 2), to: Math.min(keys.length, at + FIRST_TURNS) };
  }, [keys, drawn, place]);

  const metrics = useRef<RowMetrics & { heights: Map<string, number>; width: number }>({
    columns: 1,
    gap: 0,
    width: 0,
    heights: new Map(),
    fallback: UNSEEN,
  });
  const [gap, setGap] = useState(0);
  const parts = useMemo(
    () =>
      rowParts(
        keys,
        { columns: 1, gap, heights: drawn?.heights ?? new Map(), fallback: UNSEEN },
        range,
        [lastAsked, ...(drawn?.kept ?? [])],
      ),
    [keys, gap, range, drawn, lastAsked],
  );

  const look = useCallback<NearTurns["look"]>(
    (scroller, column, { atEnd, now }) => {
      if (keys.length === 0 || scroller.clientHeight === 0) return false;
      const m = metrics.current;
      const width = column.clientWidth;
      // Words wrap differently in another width.
      const rewrapped = width !== m.width && m.heights.size > 0;
      if (width !== m.width) m.heights.clear();
      m.width = width;
      m.gap = parseFloat(getComputedStyle(column).rowGap) || 0;
      for (const child of column.children) {
        const id = (child as HTMLElement).dataset.turn;
        if (id) m.heights.set(id, child.getBoundingClientRect().height);
      }

      const top = scroller.getBoundingClientRect().top - column.getBoundingClientRect().top;
      const bottom = atEnd ? Infinity : top + scroller.clientHeight;
      const selected = selectedTurns(column, keys);
      const within = (margin: number) => {
        const seen = linesBetween(keys, m, top - margin, bottom + margin);
        // Past the last turn is the message that is being written.
        const from = Math.min(seen.from, keys.length - 1);
        return {
          from: Math.min(from, ...selected),
          to: Math.max(seen.to, from + 1, ...selected.map((at) => at + 1)),
        };
      };
      const near = within(NEAR);
      const far = within(FAR);
      const enough = range.from <= near.from && range.to >= near.to;
      const tooMany = range.from < far.from || range.to > far.to;
      if (enough && !tooMany && !rewrapped && m.gap === gap) return false;

      const { from, to } = within(DRAWN);
      const next: Drawn = {
        from: keys[from],
        to: to === keys.length ? null : keys[to - 1],
        heights: new Map(m.heights),
        kept: mustStay(column),
      };
      const draw = () => {
        setGap(m.gap);
        setDrawn(next);
      };
      if (now) flushSync(draw);
      else draw();
      return true;
    },
    [keys, range, gap],
  );

  return { parts, look };
}
