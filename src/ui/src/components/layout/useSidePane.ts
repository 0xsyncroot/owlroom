import { useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { computePaneLayout, type SidePaneLayout } from "./sidePaneLayout";

interface Measured {
  /** Width the center view and the pane share. */
  combined: number;
  /** The center view's box inside the layout row, for the full-width mode. */
  center: { left: number; top: number; width: number; height: number };
  /** From the center view's left edge to the end of the row. */
  toEnd: number;
}

/** Measures the center view (the element before the pane) and the pane. */
function useMeasuredLayout(wrapperRef: RefObject<HTMLDivElement | null>) {
  const [measured, setMeasured] = useState<Measured | null>(null);

  useLayoutEffect(() => {
    const wrapper = wrapperRef.current;
    const center = wrapper?.previousElementSibling;
    if (!wrapper || !(center instanceof HTMLElement) || typeof ResizeObserver === "undefined") {
      return;
    }
    const measure = () => {
      // Out of flow in full mode, so it takes no width from the center.
      const own = wrapper.dataset.layout === "full" ? 0 : wrapper.offsetWidth;
      setMeasured({
        combined: center.offsetWidth + own,
        center: {
          left: center.offsetLeft,
          top: center.offsetTop,
          width: center.offsetWidth,
          height: center.offsetHeight,
        },
        toEnd: (wrapper.parentElement?.clientWidth ?? 0) - center.offsetLeft,
      });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(center);
    observer.observe(wrapper);
    return () => observer.disconnect();
  }, [wrapperRef]);

  return measured;
}

export interface SidePane {
  wrapperRef: RefObject<HTMLDivElement | null>;
  layout: SidePaneLayout;
  style: CSSProperties;
  /** Whether both fit side by side. */
  fits: boolean;
}

/** A pane beside the center view, or over it when the window is too narrow
 *  for both. When `cover` asks for it, the pane also covers what is right of
 *  the center; nothing under it changes its size. `desired` is the width the person last
 *  chose. The wrapper is the center's next sibling. */
export function useSidePane(desired: number, cover = false): SidePane {
  const wrapperRef = useRef<HTMLDivElement>(null);
  const measured = useMeasuredLayout(wrapperRef);
  const natural = computePaneLayout(measured?.combined ?? null, desired);
  const fits = natural.mode === "side";
  const full = cover || !fits;

  // Keep keyboard focus out of what is underneath.
  useLayoutEffect(() => {
    const wrapper = wrapperRef.current;
    if (!full || !wrapper) return;
    const covered = [wrapper.previousElementSibling];
    for (let next = wrapper.nextElementSibling; cover && next; next = next.nextElementSibling) {
      covered.push(next);
    }
    covered.forEach((element) => element?.setAttribute("inert", ""));
    return () => covered.forEach((element) => element?.removeAttribute("inert"));
  }, [full, cover]);

  if (full) {
    const style = { ...measured?.center };
    if (cover && measured) style.width = Math.max(measured.toEnd, measured.center.width);
    return { wrapperRef, layout: { mode: "full" }, style, fits };
  }
  const style = { "--side-pane-w": `${natural.width}px` } as CSSProperties;
  return { wrapperRef, layout: natural, style, fits };
}
