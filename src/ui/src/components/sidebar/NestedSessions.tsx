import { useMemo } from "react";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { NestedSession } from "../sessions/sessionGroup";
import { TabDragGhost } from "../shared/TabDragGhost";
import { SessionRow } from "./SessionRow";
import { SidebarRows } from "./SidebarRows";
import { useSessionDrag } from "./useSessionDrag";

const idOf = ({ session }: NestedSession<ChatSession>) => session.id;

/** The rows under a session: the others that work on the same files. */
export function NestedSessions({
  workspaceId,
  main,
  nested,
  selectedId,
  label,
}: {
  workspaceId: string;
  main: ChatSession;
  nested: readonly NestedSession<ChatSession>[];
  /** Null while another workspace is open. */
  selectedId: string | null;
  label: string;
}) {
  const sessions = useMemo(() => nested.map((n) => n.session), [nested]);
  const drag = useSessionDrag(workspaceId, main, sessions);
  const renaming = useAppStore((s) =>
    s.renamingSession?.place === "sidebar" ? s.renamingSession.id : null,
  );
  return (
    <div role="group" aria-label={label}>
      <SidebarRows items={nested} keyOf={idOf} keep={[selectedId, renaming, drag.draggingId]}>
        {({ session, depth }) => (
          <SessionRow
            session={session}
            depth={depth}
            selected={session.id === selectedId}
            drag={drag}
          />
        )}
      </SidebarRows>
      {drag.dragGhost && drag.draggingId !== null && <TabDragGhost ghost={drag.dragGhost} />}
    </div>
  );
}
