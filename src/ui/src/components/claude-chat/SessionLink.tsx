import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { openSession } from "../sessions/sessionActions";
import { isMadeByClaude, sessionTitle } from "../sessions/sessionGroup";
import { sessionNameIn } from "../sessions/sessionName";
import { useChatSurface } from "./chatSurface";
import styles from "./Work.module.css";

interface Place {
  workspaceId: string;
  sessionId: string;
}

const machineOf = (s: AppState, workspaceId: string) =>
  s.workspaces.find((w) => w.id === workspaceId)?.remote_connection_id ?? null;

/** The session with this id, or the only one of the same machine that Claude
 *  knows by this name, else the only one with it as its title. */
function findSession(s: AppState, from: string, name: string, id: string | null): Place | null {
  const all = Object.entries(s.sessionsByWorkspace).flatMap(([workspaceId, sessions]) =>
    sessions.filter((c) => c.status === "Active").map((session) => ({ workspaceId, session })),
  );
  const own = all.find(({ session }) => session.id === from);
  const only = (found: typeof all): Place | null =>
    found.length === 1 ? { workspaceId: found[0].workspaceId, sessionId: found[0].session.id } : null;
  if (id !== null) return only(all.filter(({ session }) => session.id === id));
  if (!own) return null;
  const others = all.filter(
    ({ workspaceId, session }) =>
      session.id !== from && machineOf(s, workspaceId) === machineOf(s, own.workspaceId),
  );
  // A session gets a name when it opens another one, maybe after it was listed.
  const calls = (c: ChatSession) => c.claude_name ?? s.claudeSessions[c.id]?.claude_name;
  const called = others.filter(({ session }) => calls(session) === name);
  return only(called.length > 0 ? called : others.filter(({ session }) => sessionTitle(session) === name));
}

/** The name of a session that Claude wrote to, got a message from or opened.
 *  Leads there when it is in the sidebar, and says what it is called there
 *  when Claude made the name up. */
export function SessionLink({ name, id = null }: { name: string; id?: string | null }) {
  const { sessionId } = useChatSurface();
  const shown = useAppStore((s) => {
    const place = findSession(s, sessionId, name, id);
    if (!place) return null;
    return isMadeByClaude(name) ? sessionNameIn(s, place.workspaceId, place.sessionId) : name;
  });
  if (shown === null) return <span className={styles.cardName}>{name}</span>;
  return (
    <button
      type="button"
      className={styles.link}
      onClick={() => {
        const place = findSession(useAppStore.getState(), sessionId, name, id);
        if (place) openSession(place.workspaceId, place.sessionId);
      }}
    >
      {shown}
    </button>
  );
}
