import type { MouseEvent } from "react";
import type { RowMenuTarget, SessionPlace } from "../../stores/slices/sessionListSlice";
import { useAppStore } from "../../stores/useAppStore";

/** Open a row's menu where the mouse is; for the menu key and for a button,
 *  right below the row or the button. */
export function openRowMenuAt(
  e: MouseEvent<HTMLElement>,
  target: RowMenuTarget,
  place: SessionPlace = "sidebar",
): void {
  e.preventDefault();
  e.stopPropagation();
  const rect = e.currentTarget.getBoundingClientRect();
  const byMouse =
    e.type === "contextmenu" &&
    e.clientX >= rect.left &&
    e.clientX <= rect.right &&
    e.clientY >= rect.top &&
    e.clientY <= rect.bottom &&
    // Ctrl+click opens it on a Mac.
    (e.button === 2 || e.ctrlKey);
  useAppStore.getState().openRowMenu({
    ...target,
    place,
    x: byMouse ? e.clientX : rect.left + (e.type === "contextmenu" ? 24 : 0),
    y: byMouse ? e.clientY : rect.bottom + 2,
  });
}
