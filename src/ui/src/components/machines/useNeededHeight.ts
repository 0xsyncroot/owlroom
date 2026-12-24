import { useLayoutEffect, type RefObject } from "react";

/** Keeps `--rows` on `group` at the height that `rows` would like to have, so
 *  that the groups of a list can share what there is. No render for it. */
export function useNeededHeight(
  group: RefObject<HTMLElement | null>,
  rows: RefObject<HTMLElement | null>,
  open: boolean,
): void {
  useLayoutEffect(() => {
    const [box, inner] = [group.current, rows.current];
    if (!open || !box || !inner) return;
    const tell = () => box.style.setProperty("--rows", `${inner.offsetHeight}px`);
    tell();
    const sizes = new ResizeObserver(tell);
    sizes.observe(inner);
    return () => sizes.disconnect();
  }, [group, rows, open]);
}
