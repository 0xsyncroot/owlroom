import { useAppStore, type AppState } from "../../stores/useAppStore";
import { openSession } from "../sessions/sessionActions";
import { sessionTitle } from "../sessions/sessionGroup";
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
  const called = others.filter(({ session }) => session.claude_name === name);
  return only(called.length > 0 ? called : others.filter(({ session }) => sessionTitle(session) === name));
}

/** The name of a session that Claude wrote to, got a message from or opened.
 *  Leads there when it is in the sidebar. */
export function SessionLink({ name, id = null }: { name: string; id?: string | null }) {
  const { sessionId } = useChatSurface();
  const known = useAppStore((s) => findSession(s, sessionId, name, id) !== null);
  if (!known) return <span className={styles.cardName}>{name}</span>;
  return (
    <button
      type="button"
      className={styles.link}
      onClick={() => {
        const place = findSession(useAppStore.getState(), sessionId, name, id);
        if (place) openSession(place.workspaceId, place.sessionId);
      }}
    >
      {name}
    </button>
  );
}
