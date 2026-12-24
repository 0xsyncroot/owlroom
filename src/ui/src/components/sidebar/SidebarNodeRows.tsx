import { memo, useCallback, useMemo } from "react";
import type { DropTarget } from "../../hooks/useTabDragReorder";
import type { SidebarRowRenderer } from "./FactoryGroup";
import { SidebarNodeRow, sidebarNodeKey } from "./SidebarNodeRow";
import { SidebarRows } from "./SidebarRows";
import { nodeWorkspaces, type SidebarNode } from "./sidebarTree";
import { WorkspaceRow, type WorkspaceRowActions } from "./WorkspaceRow";

interface SidebarNodeRowsProps {
  nodes: readonly SidebarNode[];
  rowsAbove: number;
  selectedId: string | null;
  /** Workspaces whose rows exist also while they are out of sight. */
  keep: readonly (string | null)[];
  dragEnabled: boolean;
  draggingId: string | null;
  dropTarget: DropTarget<string> | null;
  jumpNumberFor: (workspaceId: string) => number | undefined;
  actions: WorkspaceRowActions;
}

/** The sessions and factories of one group, however the list is grouped. */
export const SidebarNodeRows = memo(function SidebarNodeRows({
  nodes,
  rowsAbove,
  selectedId,
  keep,
  dragEnabled,
  draggingId,
  dropTarget,
  jumpNumberFor,
  actions,
}: SidebarNodeRowsProps) {
  const renderRow = useCallback<SidebarRowRenderer>(
    (ws, { dragEnabled: draggable, jumpNumber, lead, child }) => (
      <WorkspaceRow
        key={ws.id}
        workspaceId={ws.id}
        selected={selectedId === ws.id}
        dragEnabled={draggable}
        jumpNumber={jumpNumber}
        isDragging={draggable && draggingId === ws.id}
        dropPlacement={draggable && dropTarget?.id === ws.id ? dropTarget.placement : null}
        actions={actions}
        lead={lead}
        child={child}
      />
    ),
    [selectedId, draggingId, dropTarget, actions],
  );
  const kept = useMemo(
    () => nodes.filter((n) => nodeWorkspaces(n).some((ws) => keep.includes(ws.id))).map(sidebarNodeKey),
    [nodes, keep],
  );
  return (
    <SidebarRows items={nodes} keyOf={sidebarNodeKey} rowsAbove={rowsAbove} keep={kept}>
      {(node) => (
        <SidebarNodeRow
          node={node}
          renderRow={renderRow}
          dragEnabled={dragEnabled}
          jumpNumberFor={jumpNumberFor}
        />
      )}
    </SidebarRows>
  );
});
