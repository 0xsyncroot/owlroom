import type { AppState } from "../../stores/useAppStore";
import { LOCAL_VIEWER } from "../../types/claudeSession";
import type { TeamMember, TeamPlace } from "../../types/claudeTeam";
import { ownViewerId } from "../claude-session/people";
import { sessionNameIn } from "../sessions/sessionName";

/** From this many people on there is a search, and who is in the open session
 *  stands under its own heading. */
export const MANY = 12;

/** The people of a machine that doesn't list them: everyone who watches one of
 *  its sessions. Who is connected but in no session stays unknown. */
export function teamFromSessions(
  s: Pick<AppState, "claudeSessions" | "claudeViewerIds" | "coworkIdentity">,
  connectionId: string | null,
): TeamMember[] {
  const team = new Map<string, TeamMember>();
  for (const session of Object.values(s.claudeSessions)) {
    if (session.connectionId !== connectionId) continue;
    const ownId = ownViewerId(s, session);
    for (const viewer of session.viewers) {
      let member = team.get(viewer.id);
      if (!member) {
        member = {
          id: viewer.id,
          name: viewer.name,
          role: viewer.role,
          color: viewer.color ?? null,
          emoji: viewer.emoji,
          is_host: viewer.id === LOCAL_VIEWER,
          is_you: viewer.id === ownId,
          sessions: [],
        };
        team.set(viewer.id, member);
      }
      member.sessions.push({
        chat_session_id: session.chat_session_id,
        workspace_id: session.workspace_id,
        state: session.typing.includes(viewer.id) ? "typing" : "looking",
      });
    }
  }
  return [...team.values()];
}

/** `next`, with the objects of `before` for whoever is the same as then. A
 *  machine always tells the whole list, and only a changed row is drawn. */
export function keepUnchanged(
  before: readonly TeamMember[],
  next: readonly TeamMember[],
): TeamMember[] {
  const known = new Map(before.map((member) => [member.id, member]));
  return next.map((member) => {
    const old = known.get(member.id);
    return old && JSON.stringify(old) === JSON.stringify(member) ? old : member;
  });
}

/** Those who are in a session, and the others, each in their order. */
export function bySession(team: readonly TeamMember[], sessionId: string | null) {
  const here: TeamMember[] = [];
  const elsewhere: TeamMember[] = [];
  for (const member of team) {
    const isHere = member.sessions.some((place) => place.chat_session_id === sessionId);
    (isHere ? here : elsewhere).push(member);
  }
  return { here, elsewhere };
}

/** The host first, then by name; then this person, and last who is away. */
export function inTeamOrder(team: readonly TeamMember[]): TeamMember[] {
  const rank = (m: TeamMember) => (m.is_away ? 3 : m.is_you ? 2 : m.is_host ? 0 : 1);
  return [...team].sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}

export interface PlaceRow {
  workspaceId: string;
  sessionId: string;
  /** Null for a session this window doesn't have. */
  name: string | null;
  /** Its project, on the first session of each. */
  project: string | null;
  typing: boolean;
}

/** The sessions somebody is in, those of one project together. */
export function placeRows(
  s: Pick<AppState, "workspaces" | "repositories" | "sessionsByWorkspace"> &
    Partial<Pick<AppState, "claudeSessions">>,
  places: readonly TeamPlace[],
): PlaceRow[] {
  const rows = places.map((place): PlaceRow => {
    const ws = s.workspaces.find((w) => w.id === place.workspace_id);
    const known = s.sessionsByWorkspace[place.workspace_id]?.some(
      (c) => c.id === place.chat_session_id,
    );
    return {
      workspaceId: place.workspace_id,
      sessionId: place.chat_session_id,
      name: ws ? sessionNameIn(s, ws.id, known ? place.chat_session_id : null) : null,
      project: s.repositories.find((r) => r.id === ws?.repository_id)?.name ?? null,
      typing: place.state === "typing",
    };
  });
  rows.sort((a, b) => (a.project ?? "").localeCompare(b.project ?? ""));
  return rows.map((row, i) =>
    i > 0 && rows[i - 1].project === row.project ? { ...row, project: null } : row,
  );
}
