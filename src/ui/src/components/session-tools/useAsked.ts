import { useCallback, useEffect, useRef, useState } from "react";

/** What `ask` answers: once now, and again with `reload`. An answer to an
 *  older question counts no more. */
export function useAsked<T>(ask: () => Promise<T>) {
  const [answer, setAnswer] = useState<T | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<unknown>(null);
  const newest = useRef(0);
  const reload = useCallback(() => {
    const nth = ++newest.current;
    const now = (change: () => void) => {
      if (newest.current === nth) change();
    };
    setLoading(true);
    setError(null);
    ask()
      .then(
        (found) => now(() => setAnswer(found)),
        (e) =>
          now(() => {
            console.error("[session-tools] no answer:", e);
            setError(e);
          }),
      )
      .finally(() => now(() => setLoading(false)));
  }, [ask]);
  useEffect(() => {
    reload();
    const asks = newest;
    return () => {
      asks.current++;
    };
  }, [reload]);
  return { answer, loading, error, reload };
}
