import { sidebarNodeKey } from "./SidebarNodeRow";
import type { SidebarNode } from "./sidebarTree";

function sameNode(a: SidebarNode, b: SidebarNode | undefined): boolean {
  if (!b || sidebarNodeKey(a) !== sidebarNodeKey(b)) return false;
  // A session's row reads everything but its id from the store.
  if (a.kind === "workspace") return b.kind === "workspace";
  return (
    b.kind === "factory" &&
    a.factory === b.factory &&
    a.lead === b.lead &&
    a.children.length === b.children.length &&
    a.children.every(({ workspace, task }, i) => {
      const other = b.children[i];
      return workspace === other.workspace && task === other.task;
    })
  );
}

interface NodeGroup {
  group: { key: string };
  nodes: SidebarNode[];
}

/**
 * Gives a group the same nodes as before while its rows are the same, so that
 * a session that changes redraws its own row and not its group.
 */
export function nodeSteadier(): (groups: readonly NodeGroup[]) => SidebarNode[][] {
  let before = new Map<string, SidebarNode[]>();
  return (groups) => {
    const now = new Map<string, SidebarNode[]>();
    const steady = groups.map(({ group, nodes }) => {
      const old = before.get(group.key) ?? [];
      const next = nodes.map((node, i) => (sameNode(node, old[i]) ? old[i] : node));
      const same = next.length === old.length && next.every((node, i) => node === old[i]);
      now.set(group.key, same ? old : next);
      return same ? old : next;
    });
    before = now;
    return steady;
  };
}
