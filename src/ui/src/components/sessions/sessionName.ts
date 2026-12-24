import { usePacedStore } from "../../hooks/usePacedStore";
import type { ChatSession } from "../../types/chat";
import type { Workspace } from "../../types/workspace";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { groupSessions, sessionNameOrNull } from "./sessionGroup";
import { liveName, unnamedName } from "./unnamed";

type Opened = { created_at?: string };
type Session = (NonNullable<Parameters<typeof sessionNameOrNull>[0]> & Opened) | null | undefined;
type Folder = (NonNullable<Parameters<typeof sessionNameOrNull>[1]> & Opened) | null | undefined;
type Id = string | null | undefined;

/** The one name of a session, for every place that shows it. `mainId` is the
 *  main session of its workspace. A row that stays on screen uses
 *  `useSessionName`. */
export function sessionName(session: Session, workspace: Folder, mainId: Id): string {
  return nameFrom(useAppStore.getState(), session, workspace, mainId);
}

/** The same, kept up to date: one without a name is called by its first
 *  message. */
export function useSessionName(session: Session, workspace: Folder, mainId: Id): string {
  return usePacedStore((s) => nameFrom(s, session, workspace, mainId));
}

type Known = Pick<AppState, "workspaces" | "sessionsByWorkspace"> &
  Partial<Pick<AppState, "claudeSessions" | "claudeFirstPrompts">>;

function nameFrom(s: Known, session: Session, workspace: Folder, mainId: Id): string {
  return (
    sessionNameOrNull(session, workspace, mainId) ??
    unnamedName(s, session?.id, session?.created_at ?? workspace?.created_at)
  );
}

/** The same when only the ids are at hand. `sessionId` is null for a row
 *  without a session. */
export function sessionNameIn(s: Known, workspaceId: string, sessionId: Id): string {
  const sessions: ChatSession[] | undefined = s.sessionsByWorkspace[workspaceId];
  const ws: Workspace | undefined = s.workspaces.find((w) => w.id === workspaceId);
  const mainId = groupSessions(sessions).main?.id;
  const session = sessions?.find((c) => c.id === (sessionId ?? mainId));
  if (session || !sessionId) return nameFrom(s, session, ws, mainId);
  // Another machine may tell of a session before it lists it.
  return (
    liveName(s, sessionId) ??
    sessionNameOrNull(undefined, ws, mainId) ??
    unnamedName(s, sessionId, ws?.created_at)
  );
}
