import type { ContextMenuItem } from "../shared/ContextMenu";

/** Groups of items with a line between them. Empty groups leave no line. */
export function menuOf(...groups: ContextMenuItem[][]): ContextMenuItem[] {
  return groups
    .filter((group) => group.length > 0)
    .flatMap((group, i): ContextMenuItem[] => (i === 0 ? group : [{ type: "separator" }, ...group]));
}
