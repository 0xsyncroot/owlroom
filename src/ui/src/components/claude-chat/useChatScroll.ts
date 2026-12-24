import { useCallback, useLayoutEffect, useRef, useState, type RefObject } from "react";

const NEAR_END = 40;

/** Draws only the turns near the visible part, see `useNearTurns`. */
export interface TurnDrawer {
  /** Another one when other turns are drawn. */
  parts: unknown;
  look: (scroller: HTMLElement, column: HTMLElement, how: { atEnd: boolean; now: boolean }) => boolean;
}

interface Anchor {
  element: Element;
  /** Its place in the visible part. */
  top: number;
}

/** The turn at the top of what a person reads, null at the end. */
export type ReadingPlace = { id: string; top: number } | null;

/** Where the person was when they left, and where to put it when they leave. */
export interface PlaceKeeper {
  before: { turn: ReadingPlace; newest: string } | undefined;
  keep: (turn: ReadingPlace, newest: string) => void;
}

export interface ChatScroll {
  scrollerRef: RefObject<HTMLDivElement | null>;
  columnRef: RefObject<HTMLDivElement | null>;
  /** Away from the end, and whether something came meanwhile. */
  away: "no" | "yes" | "new";
  handleScroll: () => void;
  toEnd: () => void;
  /** Keep `element` where it is while what it opened grows. */
  hold: (element: Element) => void;
}

/**
 * The scroller has one child with everything in it; the column in there has
 * one child for each turn, and one without a name for turns that are not
 * drawn, marked `data-turn-space`.
 *
 * Follow the end of the conversation while the person is there, and never
 * move what they read when they are not. All scrolling is the browser's own;
 * this only corrects the position when the height of the content changes,
 * before it is painted.
 *
 * `newest` changes when something new came at the end; `onNearStart` is
 * called when the person gets close to the first entry.
 */
export function useChatScroll(
  newest: string,
  onNearStart: () => void,
  keeper?: PlaceKeeper,
  drawer?: TurnDrawer,
): ChatScroll {
  const scrollerRef = useRef<HTMLDivElement>(null);
  const columnRef = useRef<HTMLDivElement>(null);
  const following = useRef(true);
  const lastTop = useRef(0);
  const anchor = useRef<Anchor | null>(null);
  /** For when the anchor is gone: how much was below the first line in sight. */
  const below = useRef(0);
  const latest = useRef(newest);
  const [away, setAway] = useState<ChatScroll["away"]>("no");
  const nearStart = useRef(onNearStart);
  useLayoutEffect(() => {
    nearStart.current = onNearStart;
  });

  const keeperRef = useRef(keeper);
  useLayoutEffect(() => {
    keeperRef.current = keeper;
  });
  /** By name: the elements are gone by the time the person comes back. */
  const reading = useRef<ReadingPlace>(null);
  const nameAnchor = useCallback(() => {
    const now = anchor.current;
    if (!now) return;
    const turn = now.element.closest<HTMLElement>("[data-turn]");
    const id = turn?.dataset.turn;
    if (!id) return;
    const inside = now.element.getBoundingClientRect().top - turn.getBoundingClientRect().top;
    reading.current = { id, top: now.top - inside };
  }, []);

  /** Remember the first turn in sight, to put it back after a change. */
  const remember = useCallback((scroller: HTMLElement) => {
    below.current = scroller.scrollHeight - scroller.scrollTop;
    const turns = columnRef.current?.children;
    if (!turns || turns.length === 0) return;
    const edge = scroller.getBoundingClientRect().top;
    let low = 0;
    let high = turns.length - 1;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (turns[middle].getBoundingClientRect().bottom > edge) high = middle;
      else low = middle + 1;
    }
    const isSpace = (turn: Element) => (turn as HTMLElement).dataset.turnSpace !== undefined;
    // Nobody read what isn't drawn: then the turn below it, if that shows.
    const element = isSpace(turns[low]) ? turns[low + 1] : turns[low];
    const top = element ? element.getBoundingClientRect().top - edge : Infinity;
    const read = element && !isSpace(element) && top < scroller.clientHeight;
    anchor.current = read ? { element, top } : null;
    nameAnchor();
  }, [nameAnchor]);

  const drawerRef = useRef(drawer);
  const look = useCallback((now: boolean): boolean => {
    const [scroller, column] = [scrollerRef.current, columnRef.current];
    if (!scroller || !column) return false;
    return drawerRef.current?.look(scroller, column, { atEnd: following.current, now }) ?? false;
  }, []);

  /** Put what the person reads, or the end, where it was. */
  const place = useCallback((scroller: HTMLElement) => {
    if (following.current) {
      scroller.scrollTop = scroller.scrollHeight;
    } else if (anchor.current?.element.isConnected) {
      const edge = scroller.getBoundingClientRect().top;
      const moved = anchor.current.element.getBoundingClientRect().top - edge - anchor.current.top;
      if (Math.abs(moved) >= 1) scroller.scrollTop += moved;
    } else if (anchor.current) {
      scroller.scrollTop = scroller.scrollHeight - below.current;
    }
    lastTop.current = scroller.scrollTop;
  }, []);

  const settle = useCallback(
    (scroller: HTMLElement) => {
      const { scrollTop, scrollHeight, clientHeight } = scroller;
      const atEnd = scrollHeight - scrollTop - clientHeight <= NEAR_END;
      if (atEnd) following.current = true;
      // Only a move up is the person's: the end also gets away by growing.
      else if (scrollTop < lastTop.current) following.current = false;
      lastTop.current = scrollTop;
      if (following.current) setAway("no");
      else setAway((now) => (now === "no" ? "yes" : now));
      remember(scroller);
      if (scrollTop < clientHeight) nearStart.current();
      if (look(true) && !anchor.current) remember(scroller);
    },
    [remember, look],
  );

  const handleScroll = useCallback(() => {
    if (scrollerRef.current) settle(scrollerRef.current);
  }, [settle]);

  /** Where to go back to, once the conversation is there. */
  const goBack = useRef(keeper?.before?.turn ?? null);
  useLayoutEffect(
    () => () => {
      const keeper = keeperRef.current;
      if (goBack.current && keeper?.before) keeper.keep(goBack.current, keeper.before.newest);
      else keeper?.keep(following.current ? null : reading.current, latest.current);
    },
    [],
  );

  // Before the first picture of it: nothing jumps.
  const parts = drawer?.parts;
  useLayoutEffect(() => {
    drawerRef.current = drawer;
  });
  useLayoutEffect(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const before = goBack.current && keeperRef.current?.before;
    if (before?.turn && columnRef.current?.querySelector("[data-turn]")) {
      goBack.current = null;
      const turn = columnRef.current.querySelector(`[data-turn="${CSS.escape(before.turn.id)}"]`);
      if (turn) {
        following.current = false;
        anchor.current = { element: turn, top: before.turn.top };
        reading.current = before.turn;
        setAway(before.newest === latest.current ? "yes" : "new");
      }
    }
    if (scroller.clientHeight === 0) return;
    place(scroller);
    look(false);
  }, [parts, place, look]);

  useLayoutEffect(() => {
    const scroller = scrollerRef.current;
    const content = scroller?.firstElementChild;
    if (!scroller || !content) return;
    const keepPlace = () => {
      // Hidden: there is no place to keep.
      if (scroller.clientHeight === 0) return;
      place(scroller);
      settle(scroller);
    };
    const observer = new ResizeObserver(keepPlace);
    observer.observe(scroller);
    observer.observe(content);
    return () => observer.disconnect();
  }, [settle, place]);

  const known = useRef(newest);
  useLayoutEffect(() => {
    latest.current = newest;
  }, [newest]);
  useLayoutEffect(() => {
    if (known.current === newest) return;
    known.current = newest;
    if (!following.current) setAway("new");
  }, [newest]);

  const toEnd = useCallback(() => {
    const scroller = scrollerRef.current;
    following.current = true;
    setAway("no");
    if (!scroller) return;
    place(scroller);
    look(true);
  }, [place, look]);

  const hold = useCallback((element: Element) => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    following.current = false;
    anchor.current = {
      element,
      top: element.getBoundingClientRect().top - scroller.getBoundingClientRect().top,
    };
    nameAnchor();
  }, [nameAnchor]);

  return { scrollerRef, columnRef, away, handleScroll, toEnd, hold };
}
