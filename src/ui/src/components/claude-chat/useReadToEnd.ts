import { useCallback, useLayoutEffect, useRef, useState } from "react";

/** Whether a scrolling box has been seen to its end; at once when all fits. */
export function useReadToEnd<T extends HTMLElement>(id: string) {
  const boxRef = useRef<T>(null);
  const [readId, setReadId] = useState<string | null>(null);

  const check = useCallback(() => {
    const box = boxRef.current;
    if (!box || box.scrollHeight - box.scrollTop - box.clientHeight <= 2) setReadId(id);
  }, [id]);

  useLayoutEffect(() => {
    check();
    const box = boxRef.current;
    if (!box) return;
    const observer = new ResizeObserver(check);
    observer.observe(box);
    return () => observer.disconnect();
  }, [check]);

  return { boxRef, check, read: readId === id };
}
