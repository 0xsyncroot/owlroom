import { useEffect, type RefObject } from "react";
import { useAppStore } from "../../stores/useAppStore";

/** Brings the row of the open session into sight as soon as another one is
 *  opened, also from outside the list. */
export function useSelectedInSight(rows: RefObject<HTMLElement | null>): void {
  const selected = useAppStore((s) =>
    s.selectedWorkspaceId &&
    `${s.selectedWorkspaceId} ${s.selectedSessionIdByWorkspaceId[s.selectedWorkspaceId] ?? ""}`,
  );
  useEffect(() => {
    if (!selected) return;
    // Its row may be drawn for this, and the rows around it measured.
    const frame = requestAnimationFrame(() => {
      rows.current
        ?.querySelector('[role="treeitem"][aria-selected="true"]')
        ?.scrollIntoView({ block: "nearest" });
    });
    return () => cancelAnimationFrame(frame);
  }, [selected, rows]);
}
