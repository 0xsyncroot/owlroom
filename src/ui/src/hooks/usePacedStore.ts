import { useSyncExternalStore } from "react";
import { useAppStore, type AppState } from "../stores/useAppStore";

// Lists that show every session. Fifty sessions that print write to the
// store hundreds of times a second, and no one can read a row that often.
// These lists hear of changes together, at most four times a second, and
// not at all while the window is hidden. The first change after a quiet
// moment shows at once.

export const PACE_MS = 250;

const listeners = new Set<() => void>();
let unsubscribe: (() => void) | null = null;
let timer: ReturnType<typeof setTimeout> | null = null;
let toldAt = -PACE_MS;

function tell(): void {
  timer = null;
  toldAt = performance.now();
  for (const listener of [...listeners]) listener();
}

function onChange(): void {
  if (timer !== null || document.visibilityState === "hidden") return;
  const wait = toldAt + PACE_MS - performance.now();
  if (wait <= 0) tell();
  else timer = setTimeout(tell, wait);
}

/** For a change the person made in the list itself: it shows at once. */
export function showPacedNow(): void {
  if (timer !== null) clearTimeout(timer);
  tell();
}

function onVisibility(): void {
  if (document.visibilityState !== "hidden") {
    onChange();
  } else if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  if (!unsubscribe) {
    const stop = useAppStore.subscribe(onChange);
    document.addEventListener("visibilitychange", onVisibility);
    unsubscribe = () => {
      stop();
      document.removeEventListener("visibilitychange", onVisibility);
      if (timer !== null) clearTimeout(timer);
      timer = null;
      toldAt = -PACE_MS;
    };
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size > 0) return;
    unsubscribe?.();
    unsubscribe = null;
  };
}

/** `useAppStore` for a list of sessions. The selector must return the same
 *  value for the same state. Not for what a person types or picks. */
export function usePacedStore<T>(selector: (state: AppState) => T): T {
  return useSyncExternalStore(subscribe, () => selector(useAppStore.getState()));
}
