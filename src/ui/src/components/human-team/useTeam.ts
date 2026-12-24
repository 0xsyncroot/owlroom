import { useEffect, useMemo, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { showPacedNow, usePacedStore } from "../../hooks/usePacedStore";
import { listTeam } from "../../services/tauri/claudeTeam";
import { THIS_MACHINE } from "../../stores/slices/claudeTeamSlice";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { LOCAL_VIEWER } from "../../types/claudeSession";
import type { TeamChanged, TeamMember } from "../../types/claudeTeam";
import { sharedFollow } from "../../utils/sharedFollow";
import { isMissingOnHost } from "../claude-session/openError";
import { inTeamOrder, keepUnchanged, teamFromSessions } from "./team";

/** Until the next session has taken the place of the one that goes. */
const CHANGE_MS = 1;

const followTeam = sharedFollow((connectionId: string | null) => {
  let stopped = false;
  let told = false;
  const store = useAppStore.getState();
  const load = () =>
    listTeam(connectionId).then(
      (members) => {
        // An event that came meanwhile is newer than this answer.
        if (stopped || told) return;
        store.setClaudeTeam(connectionId, members);
        // Somebody waits for the first list.
        showPacedNow();
      },
      (error) => {
        if (stopped) return;
        if (!told) store.setClaudeTeam(connectionId, null);
        if (!isMissingOnHost(error)) console.error("Failed to list the team:", error);
      },
    );
  const listeners = Promise.all([
    listen<TeamChanged>("claude-team", ({ payload }) => {
      if (payload.connection_id !== connectionId) return;
      told = true;
      store.setClaudeTeam(connectionId, payload.members);
    }),
    listen<{ connection_id: string }>("remote-events-lost", ({ payload }) => {
      if (payload.connection_id !== connectionId) return;
      told = false;
      void load();
    }),
  ]);
  void listeners.then(load);
  return () => {
    stopped = true;
    void listeners.then((all) => all.forEach((unlisten) => unlisten()));
    store.setClaudeTeam(connectionId, null);
  };
}, CHANGE_MS);

const NO_SESSIONS: AppState["claudeSessions"] = {};

/** The name of the person whose machine it is, once it is known. */
export function useHostName(connectionId: string): string | null {
  // A machine that is away has nobody to ask; it tells anew once it is back.
  const connected = useAppStore((s) => s.activeRemoteIds.includes(connectionId));
  useEffect(() => (connected ? followTeam(connectionId) : undefined), [connected, connectionId]);
  return usePacedStore(
    (s) =>
      s.claudeTeams[connectionId]?.find((person) => person.is_host)?.name ??
      Object.values(s.claudeSessions)
        .find((session) => session.connectionId === connectionId)
        ?.viewers.find((viewer) => viewer.id === LOCAL_VIEWER)?.name ??
      null,
  );
}

/** The people on a machine, kept up to date while this is mounted. `null` is
 *  this machine. Fifty people come, go and type all the time: they are told
 *  at most four times a second, and who didn't change stays the same object. */
export function useTeam(connectionId: string | null): TeamMember[] {
  useEffect(() => followTeam(connectionId), [connectionId]);
  const told = usePacedStore((s) => s.claudeTeams[connectionId ?? THIS_MACHINE]);
  // Only an older machine makes us look at the sessions.
  const claudeSessions = usePacedStore((s) => (told ? NO_SESSIONS : s.claudeSessions));
  const claudeViewerIds = useAppStore((s) => s.claudeViewerIds);
  const coworkIdentity = useAppStore((s) => s.coworkIdentity);
  const last = useRef<TeamMember[]>([]);
  const team = useMemo(
    () =>
      keepUnchanged(
        last.current,
        inTeamOrder(
          told ??
            teamFromSessions({ claudeSessions, claudeViewerIds, coworkIdentity }, connectionId),
        ),
      ),
    [told, claudeSessions, claudeViewerIds, coworkIdentity, connectionId],
  );
  useEffect(() => {
    last.current = team;
  }, [team]);
  return team;
}
