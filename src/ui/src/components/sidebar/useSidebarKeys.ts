import { useState, type FocusEvent, type KeyboardEvent } from "react";
import { useAppStore } from "../../stores/useAppStore";
import { rowBeside } from "./rowBeside";

const ROW = "[data-sidebar-row]";

const levelOf = (row: Element) => Number(row.getAttribute("aria-level"));

/** The row it hangs below. What others hang below always exists. */
function above(list: HTMLElement, row: HTMLElement): HTMLElement | undefined {
  const rows = [...list.querySelectorAll<HTMLElement>(ROW)];
  return rows
    .slice(0, rows.indexOf(row))
    .reverse()
    .find((other) => levelOf(other) < levelOf(row));
}

/** Fold or unfold a row by its own arrow. False when there is nothing to do. */
function fold(row: HTMLElement, open: boolean): boolean {
  const arrow = row.querySelector<HTMLElement>("[data-row-fold]");
  if (!arrow || (arrow.getAttribute("aria-expanded") === "true") === open) return false;
  arrow.click();
  return true;
}

/**
 * The keys of the list, as in any tree: up and down go from row to row, left
 * and right fold, Enter opens, F2 renames, and the menu key opens the menu.
 * Tab enters the list at the open session.
 */
export function useSidebarKeys() {
  const [inside, setInside] = useState(false);

  const onFocus = (e: FocusEvent<HTMLElement>) => {
    if (e.target !== e.currentTarget) return setInside(true);
    const list = e.currentTarget;
    const open = list.querySelector<HTMLElement>(`${ROW}[aria-selected="true"]`);
    (open ?? rowBeside(list, null, 1, ROW))?.focus();
  };
  const onBlur = (e: FocusEvent<HTMLElement>) => {
    if (!e.currentTarget.contains(e.relatedTarget)) setInside(false);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    const row = e.target as HTMLElement;
    // Not from a button or a field inside a row.
    if (!row.matches(ROW) || e.ctrlKey || e.metaKey || e.altKey) return;
    const list = e.currentTarget;
    const beside = (from: HTMLElement | null, step: 1 | -1) => rowBeside(list, from, step, ROW);
    switch (e.key) {
      case "ArrowDown":
        beside(row, 1)?.focus();
        break;
      case "ArrowUp":
        beside(row, -1)?.focus();
        break;
      case "Home":
        beside(null, 1)?.focus();
        break;
      case "End":
        beside(null, -1)?.focus();
        break;
      case "ArrowRight":
        if (!fold(row, true)) {
          const next = beside(row, 1);
          if (next && levelOf(next) > levelOf(row)) next.focus();
        }
        break;
      case "ArrowLeft":
        if (!fold(row, false)) above(list, row)?.focus();
        break;
      case "Enter":
      case " ":
        row.click();
        break;
      case "F2": {
        const id = row.dataset.renameId;
        if (!id) return;
        useAppStore.getState().setRenamingSession({ id, place: "sidebar" });
        break;
      }
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
  };

  return { tabIndex: inside ? -1 : 0, onFocus, onBlur, onKeyDown };
}
