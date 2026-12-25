import { useEffect, useState } from "react";

/** That Claude starts is not worth a word before that. */
export const STARTING_MS = 1000;

/** True once `value` has been true for `delayMs` without a break. */
export function useSettled(value: boolean, delayMs: number): boolean {
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    if (!value) return;
    const timer = setTimeout(() => setSettled(true), delayMs);
    return () => {
      clearTimeout(timer);
      setSettled(false);
    };
  }, [value, delayMs]);
  return value && settled;
}
