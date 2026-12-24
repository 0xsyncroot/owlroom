import { useTabDragReorder, type UseTabDragReorderResult } from "../../hooks/useTabDragReorder";
import { reorderChatSessions } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { sessionNameIn } from "../sessions/sessionName";

export type SessionDrag = UseTabDragReorderResult<ChatSession, string>;

/** Dragging the nested sessions of one row into another order. */
export function useSessionDrag(
  workspaceId: string,
  main: ChatSession | null,
  nested: readonly ChatSession[],
): SessionDrag {
  return useTabDragReorder<ChatSession, string>({
    items: nested,
    dataAttr: "nestedSession",
    orientation: "vertical",
    parseId: (raw) => raw,
    getId: (session) => session.id,
    getTitle: (session) => sessionNameIn(useAppStore.getState(), workspaceId, session.id),
    isSameGroup: (a, b) =>
      a.workspace_id === b.workspace_id &&
      (a.parent_session_id ?? main?.id) === (b.parent_session_id ?? main?.id),
    onReorder: (next) => {
      const ordered = main ? [main, ...next] : next;
      const shown = new Set(ordered.map((s) => s.id));
      const store = useAppStore.getState();
      const rest = (store.sessionsByWorkspace[workspaceId] ?? []).filter((s) => !shown.has(s.id));
      store.setSessionsForWorkspace(
        workspaceId,
        [...ordered, ...rest].map((s, i) => ({ ...s, sort_order: i })),
      );
      void reorderChatSessions(workspaceId, ordered.map((s) => s.id)).catch((error: unknown) =>
        console.error("[sessions] could not save the order:", error),
      );
    },
  });
}
