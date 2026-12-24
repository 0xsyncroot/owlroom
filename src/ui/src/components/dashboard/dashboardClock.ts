import { useCallback, useSyncExternalStore } from "react";
import { subscribeSecond } from "../../hooks/useNow";

// A duration on the dashboard. A subscriber of the shared clock reads its
// text, not the time, so it re-renders only when the text changes: once a
// minute, or each second in a running session's first minute.

/** "42s" (only with `seconds`), "4m", "2h 5m", "3d". Null under a minute
 *  without `seconds`. */
export function durationText(ms: number, seconds: boolean): string | null {
  const total = Math.max(0, Math.floor(ms / 1000));
  if (total < 60) return seconds ? `${total}s` : null;
  const minutes = Math.floor(total / 60);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  if (hours >= 24) return `${Math.floor(hours / 24)}d`;
  return minutes % 60 === 0 ? `${hours}h` : `${hours}h ${minutes % 60}m`;
}

export function useDuration(sinceMs: number | null, seconds: boolean): string | null {
  const read = useCallback(
    () => (sinceMs === null ? null : durationText(Date.now() - sinceMs, seconds)),
    [sinceMs, seconds],
  );
  return useSyncExternalStore(subscribeSecond, read);
}
