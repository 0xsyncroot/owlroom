import { useCallback, useEffect, useLayoutEffect, useRef, type RefObject } from "react";

const NEAR_START = 8;

/**
 * Where a list of windowed rows stands: at its start while the person is
 * there, else on the row they look at, whatever comes in above or below it.
 * Call it before `useWindowedRows`, which looks at the position this one sets.
 *
 * `start` is for a list that begins anew, as after a search.
 */
export function useKeptPlace(scrollerRef: RefObject<HTMLElement | null>, start: string) {
  const atStart = useRef(true);
  const anchor = useRef<{ row: Element; top: number } | null>(null);

  const remember = useCallback(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    atStart.current = scroller.scrollTop <= NEAR_START;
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
    if (atStart.current) {
      scroller.scrollTop = 0;
    } else if (held?.row.isConnected) {
      const moved =
        held.row.getBoundingClientRect().top - scroller.getBoundingClientRect().top - held.top;
      if (Math.abs(moved) >= 1) scroller.scrollTop += moved;
    }
    remember();
  }, [scrollerRef, remember]);

  const began = useRef(start);
  useLayoutEffect(() => {
    if (began.current !== start) {
      began.current = start;
      atStart.current = true;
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
