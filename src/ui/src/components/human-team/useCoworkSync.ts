import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { listSharedProjects, listSharedWorkspaces } from "../../services/tauri/claudeTeam";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { SessionTagged } from "../../types/claudeTeam";
import { playAskSound } from "../../utils/notificationSound";
import { isMissingOnHost } from "../claude-session/openError";

/** Whether the person has this session in front of them. */
function isOnScreen(s: AppState, workspaceId: string, sessionId: string): boolean {
  return (
    s.selectedWorkspaceId === workspaceId &&
    s.selectedSessionIdByWorkspaceId[workspaceId] === sessionId &&
    document.hasFocus()
  );
}

/** Being there is all it takes: no dot and no notice for it any more. */
function clearSeen(): void {
  const s = useAppStore.getState();
  const workspaceId = s.selectedWorkspaceId;
  const sessionId = workspaceId && s.selectedSessionIdByWorkspaceId[workspaceId];
  if (!workspaceId || !sessionId || !isOnScreen(s, workspaceId, sessionId)) return;
  s.setClaudeTagged(sessionId, null);
  s.removeTagNotice(sessionId);
}

/** Take over what the machine of each session says, when it changes. It may
 *  say "tagged" again after the person has been there, before it knows. */
function followTags(state: AppState, previous: AppState): void {
  for (const [id, after] of Object.entries(state.claudeSessions)) {
    const before = previous.claudeSessions[id];
    if (after === before || !!after.tagged === !!before?.tagged) continue;
    const tagged = after.tagged === true && !isOnScreen(state, after.workspace_id, id);
    state.setClaudeTagged(id, tagged ? after.workspace_id : null);
    if (!tagged) state.removeTagNotice(id);
  }
  for (const id of Object.keys(state.claudeTagged)) {
    if (state.claudeSessions[id] || !previous.claudeSessions[id]) continue;
    state.setClaudeTagged(id, null);
    state.removeTagNotice(id);
  }
}

const hasParent = (s: AppState, tag: SessionTagged) =>
  !!s.sessionsByWorkspace[tag.workspace_id]?.find((c) => c.id === tag.chat_session_id)?.parent_session_id;

function onTagged(tag: SessionTagged): void {
  const s = useAppStore.getState();
  if (isOnScreen(s, tag.workspace_id, tag.chat_session_id)) return;
  s.setClaudeTagged(tag.chat_session_id, tag.workspace_id);
  if (document.visibilityState === "hidden") return;
  s.addTagNotice(tag);
  // The system tells it, with sound, while another app is in front (Rust).
  if (!document.hasFocus()) return;
  // A question of Claude on this machine has rung already. What a session
  // under a lead does rings for nobody.
  if (tag.by === null && tag.connection_id === null && !hasParent(s, tag)) return;
  playAskSound().catch((error) => console.error("Failed to play the sound of a tag:", error));
}

/** What is shared as a whole. An app without it gets no switches for it. */
async function loadScopes(): Promise<void> {
  const store = useAppStore.getState();
  try {
    const [workspaces, projects] = await Promise.all([listSharedWorkspaces(), listSharedProjects()]);
    store.setRemoteScopes({ workspaces, projects });
  } catch (error) {
    store.setRemoteScopes(null);
    if (!isMissingOnHost(error)) console.error("Failed to list what is shared:", error);
  }
}

/** App-level: the tags of this person, and which workspaces and projects are
 *  open to others as a whole. */
export function useCoworkSync(): void {
  useEffect(() => {
    const unsubscribe = useAppStore.subscribe((state, previous) => {
      if (state.claudeSessions !== previous.claudeSessions) followTags(state, previous);
      if (
        state.selectedWorkspaceId !== previous.selectedWorkspaceId ||
        state.selectedSessionIdByWorkspaceId !== previous.selectedSessionIdByWorkspaceId
      ) {
        clearSeen();
      }
    });
    window.addEventListener("focus", clearSeen);
    const { setRemoteScope } = useAppStore.getState();
    const listeners = Promise.all([
      listen<SessionTagged>("claude-session-tagged", ({ payload }) => onTagged(payload)),
      listen<{ workspace_id: string; shared: boolean }>("claude-workspace-shared", ({ payload }) =>
        setRemoteScope("workspaces", payload.workspace_id, payload.shared),
      ),
      listen<{ repository_id: string; shared: boolean }>("claude-project-shared", ({ payload }) =>
        setRemoteScope("projects", payload.repository_id, payload.shared),
      ),
    ]);
    void listeners.then(loadScopes);
    return () => {
      unsubscribe();
      window.removeEventListener("focus", clearSeen);
      void listeners.then((all) => all.forEach((unlisten) => unlisten()));
    };
  }, []);
}
