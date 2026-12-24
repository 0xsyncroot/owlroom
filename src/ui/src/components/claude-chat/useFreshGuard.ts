import { useCallback, useRef } from "react";

/** Long enough for a key or click that was meant for what was there before. */
const FRESH_MS = 400;

/**
 * Something that just appeared must not take the Enter or the click of a
 * person who hasn't read it yet. `restart` when it appears or changes, and
 * drop events while `isFresh` says so.
 */
export function useFreshGuard() {
  const since = useRef(0);
  const restart = useCallback(() => {
    since.current = performance.now();
  }, []);
  const isFresh = useCallback(() => performance.now() - since.current < FRESH_MS, []);
  return { restart, isFresh };
}
