import { useCallback, useEffect, useLayoutEffect, useRef, type RefObject } from "react";

const NEAR_END = 8;

/**
 * Where a list of windowed rows stands: at its end while the person is there,
 * else on the row they look at, whatever comes in above or below it. Call it
 * before `useWindowedRows`, which looks at the position this one sets.
 *
 * `start` is for a list that begins anew at its end, as after a search.
 */
export function useKeptPlace(scrollerRef: RefObject<HTMLElement | null>, start: string) {
  const atEnd = useRef(true);
  const anchor = useRef<{ row: Element; top: number } | null>(null);
  /** From the first line in sight to the end, for when that row is gone. */
  const below = useRef(0);

  const remember = useCallback(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    below.current = scroller.scrollHeight - scroller.scrollTop;
    atEnd.current = below.current - scroller.clientHeight <= NEAR_END;
    const edge = scroller.getBoundingClientRect().top;
    const row = [...scroller.querySelectorAll("[data-row-key]")].find(
      (el) => el.getBoundingClientRect().bottom > edge,
    );
    anchor.current = row ? { row, top: row.getBoundingClientRect().top - edge } : null;
  }, [scrollerRef]);

  const keep = useCallback(() => {
    const scroller = scrollerRef.current;
    if (!scroller || scroller.clientHeight === 0) return;
    const held = anchor.current;
    if (atEnd.current) {
      scroller.scrollTop = scroller.scrollHeight;
    } else if (held?.row.isConnected) {
      const moved =
        held.row.getBoundingClientRect().top - scroller.getBoundingClientRect().top - held.top;
      if (Math.abs(moved) >= 1) scroller.scrollTop += moved;
    } else {
      scroller.scrollTop = scroller.scrollHeight - below.current;
    }
    remember();
  }, [scrollerRef, remember]);

  const began = useRef(start);
  useLayoutEffect(() => {
    if (began.current !== start) {
      began.current = start;
      atEnd.current = true;
    }
    keep();
  });

  useEffect(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    // Rows that open, and a narrower window.
    const sizes = new ResizeObserver(keep);
    sizes.observe(scroller);
    for (const child of scroller.children) sizes.observe(child);
    scroller.addEventListener("scroll", remember, { passive: true });
    return () => {
      sizes.disconnect();
      scroller.removeEventListener("scroll", remember);
    };
  }, [scrollerRef, keep, remember]);
}
