import { useState, useSyncExternalStore } from "react";

// One timer for everything on screen that counts seconds, so ten running
// agents make one repaint a second, not ten. It runs only while somebody
// listens and the window is visible.

const listeners = new Set<() => void>();
let current = Date.now();
let timer: ReturnType<typeof setInterval> | null = null;

function tick() {
  current = Date.now();
  for (const listener of listeners) listener();
}

function stop() {
  if (timer !== null) clearInterval(timer);
  timer = null;
}

function onVisibilityChange() {
  stop();
  if (document.visibilityState === "hidden") return;
  timer = setInterval(tick, 1000);
  tick();
}

/** Call `listener` once a second while the window is visible, and at once
 *  when it is shown again. */
export function subscribeSecond(listener: () => void): () => void {
  if (listeners.size === 0) {
    current = Date.now();
    document.addEventListener("visibilitychange", onVisibilityChange);
    if (document.visibilityState !== "hidden") timer = setInterval(tick, 1000);
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size > 0) return;
    document.removeEventListener("visibilitychange", onVisibilityChange);
    stop();
  };
}

const noopSubscribe = () => () => {};
const snapshot = () => current;

/**
 * The current time, re-rendering once a second while `active`. When nothing
 * is active the value freezes at the last tick (callers only read it while
 * active, or for a one-off render).
 */
export function useNow(active: boolean): number {
  // Inactive callers (and the very first render before `subscribe` refreshes
  // `current`) get the mount time so a previously idle clock never flashes a
  // stale timestamp on mount.
  const [mountedAt] = useState(Date.now);
  const live = useSyncExternalStore(active ? subscribeSecond : noopSubscribe, snapshot);
  return Math.max(mountedAt, live);
}
