import { useEffect, useState } from "react";

const TYPING_FADES_AFTER_MS = 4000;

/** Who types right now. The machine says when someone stops; should that
 *  message get lost, the note still goes away. */
export function useTypingNow(typing: string[]): string[] {
  const [stale, setStale] = useState<string[] | null>(null);
  useEffect(() => {
    if (typing.length === 0) return;
    const timer = setTimeout(() => setStale(typing), TYPING_FADES_AFTER_MS);
    return () => clearTimeout(timer);
  }, [typing]);
  return stale === typing ? [] : typing;
}
