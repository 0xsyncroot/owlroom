import { useEffect, useState } from "react";

/** True once this has been on screen for `delayMs`: someone who clicks through
 *  a list has not chosen anything yet. */
export function useStays(delayMs: number): boolean {
  const [stays, setStays] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setStays(true), delayMs);
    return () => clearTimeout(timer);
  }, [delayMs]);
  return stays;
}
