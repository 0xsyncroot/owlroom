import { useEffect, useRef, type RefObject } from "react";

/** Close something that floats when the person presses anywhere else. */
export function useDismiss(ref: RefObject<HTMLElement | null>, onClose: (() => void) | null): void {
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });
  const open = onClose !== null;
  useEffect(() => {
    if (!open) return;
    const handle = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) close.current?.();
    };
    document.addEventListener("pointerdown", handle, true);
    return () => document.removeEventListener("pointerdown", handle, true);
  }, [open, ref]);
}
