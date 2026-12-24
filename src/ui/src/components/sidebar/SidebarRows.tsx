import type { ReactNode, RefObject } from "react";
import { useWindowedRows } from "../../hooks/useWindowedRows";

/** Height of a session's row (`.wsItem`) until one was measured. */
const ROW_HEIGHT = 32;

interface SidebarRowsProps<T> {
  items: readonly T[];
  keyOf: (item: T) => string;
  children: (item: T) => ReactNode;
  /** Rows of the groups above, so that the first drawing is not longer than
   *  the list is high. */
  rowsAbove?: number;
  /** Rows that exist also while they are out of sight. */
  keep?: readonly (string | null | undefined)[];
}

/** The rows of one group. Only those in sight exist, in the list or in a
 *  group that scrolls by itself. */
export function SidebarRows<T>({ items, keyOf, children, rowsAbove, keep }: SidebarRowsProps<T>) {
  const list = useWindowedRows({ items, keyOf, estimate: ROW_HEIGHT, rowsAbove, keep, spaceAs: "div" });
  return (
    <div ref={list.ref as RefObject<HTMLDivElement | null>} onFocus={list.onFocus}>
      {/* One element for each, also for a session with others under it. */}
      {list.children((item) => (
        <div key={keyOf(item)}>{children(item)}</div>
      ))}
    </div>
  );
}
