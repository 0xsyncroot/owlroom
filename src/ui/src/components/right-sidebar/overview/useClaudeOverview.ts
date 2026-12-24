import { useEffect } from "react";
import { getClaudeOverview } from "../../../services/tauri/claudeTeam";
import { remoteConnectionForSession } from "../../../services/tauri/remoteRouting";
import { sharedListen } from "../../../services/tauri/sharedListen";
import { useAppStore } from "../../../stores/useAppStore";
import type { ClaudeOverview, ClaudeOverviewChanged } from "../../../types/claudeOverview";
import { sharedFollow } from "../../../utils/sharedFollow";
import { isMissingOnHost } from "../../claude-session/openError";

const follow = sharedFollow((sessionId: string) => {
  let stopped = false;
  let told = false;
  const store = useAppStore.getState();
  const load = () =>
    getClaudeOverview(sessionId).then(
      (overview) => {
        // An event that came meanwhile is newer than this answer.
        if (!stopped && !told) store.setClaudeOverview(sessionId, overview);
      },
      (error) => {
        if (!stopped && !isMissingOnHost(error)) {
          console.error("Failed to load the overview:", error);
        }
      },
    );
  const listeners = Promise.all([
    sharedListen<ClaudeOverviewChanged>("claude-session-overview", ({ payload }) => {
      const { chat_session_id, remote_connection_id = null, ...overview } = payload;
      if (chat_session_id !== sessionId) return;
      if (remote_connection_id !== remoteConnectionForSession(sessionId)) return;
      told = true;
      store.setClaudeOverview(sessionId, overview);
    }),
    sharedListen<{ connection_id: string }>("remote-events-lost", ({ payload }) => {
      if (payload.connection_id !== remoteConnectionForSession(sessionId)) return;
      told = false;
      void load();
    }),
  ]);
  void listeners.then(load);
  return () => {
    stopped = true;
    void listeners.then((all) => all.forEach((unlisten) => unlisten()));
    store.setClaudeOverview(sessionId, null);
  };
});

/** What a Claude session has running and which files it wrote, kept up to
 *  date while this is mounted. Null until its machine told, or for ever when
 *  that can't. */
export function useClaudeOverview(sessionId: string | null): ClaudeOverview | null {
  useEffect(() => (sessionId ? follow(sessionId) : undefined), [sessionId]);
  return useAppStore((s) => (sessionId ? (s.claudeOverviews[sessionId] ?? null) : null));
}
