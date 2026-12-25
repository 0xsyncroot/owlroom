import { useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { computePaneLayout, type SidePaneLayout } from "./sidePaneLayout";

interface Measured {
  /** Width the center view and the pane share. */
  combined: number;
  /** The center view's box inside the layout row, for the full-width mode. */
  center: { left: number; top: number; width: number; height: number };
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
 *  for both or `cover` asks for it. `desired` is the width the person last
 *  chose. The wrapper is the center's next sibling. */
export function useSidePane(desired: number, cover = false): SidePane {
  const wrapperRef = useRef<HTMLDivElement>(null);
  const measured = useMeasuredLayout(wrapperRef);
  const natural = computePaneLayout(measured?.combined ?? null, desired);
  const fits = natural.mode === "side";
  const full = cover || !fits;

  // Keep keyboard focus out of what is underneath.
  useLayoutEffect(() => {
    const center = wrapperRef.current?.previousElementSibling;
    if (!full || !(center instanceof HTMLElement)) return;
    center.setAttribute("inert", "");
    return () => center.removeAttribute("inert");
  }, [full]);

  if (full) {
    return { wrapperRef, layout: { mode: "full" }, style: { ...measured?.center }, fits };
  }
  const style = { "--side-pane-w": `${natural.width}px` } as CSSProperties;
  return { wrapperRef, layout: natural, style, fits };
}
