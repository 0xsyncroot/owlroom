import { useEffect } from "react";
import { sessionNameIn } from "../sessions/sessionName";
import { listen } from "@tauri-apps/api/event";
import i18n from "../../i18n";
import { listChatSessions } from "../../services/tauri/chatSessions";
import { getCoworkIdentity, listClaudeSessions } from "../../services/tauri/claudeSession";
import { getClaudeSignIn, type ClaudeSignInStatus } from "../../services/tauri/claudeSignIn";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { listenToDraggedFiles, sharedListen } from "../../services/tauri/sharedListen";
import type { ClaudeSessionChanged, ClaudeSessionEntry } from "../../types/claudeSession";
import {
  clearPromptStartTimeIfWorkspaceIdle,
  syncWorkspaceTurnStatus,
} from "../chat/chatTurnLifecycle";
import { authUrlIn } from "../auth/claudeAuth";
import { claudeNeedsYou } from "./claudeStatus";

/** Whether the person has this session's terminal in front of them. */
function isOnScreen(s: AppState, entry: ClaudeSessionEntry): boolean {
  return (
    s.selectedWorkspaceId === entry.workspace_id &&
    s.selectedSessionIdByWorkspaceId[entry.workspace_id] === entry.chat_session_id &&
    document.hasFocus()
  );
}

/** What ended while the person watches, or before they came, is no news. */
function markSeen(): void {
  const s = useAppStore.getState();
  const workspaceId = s.selectedWorkspaceId;
  const sessionId = workspaceId && s.selectedSessionIdByWorkspaceId[workspaceId];
  const entry = sessionId && s.claudeSessions[sessionId];
  if (entry && isOnScreen(s, entry)) s.markClaudeDoneSeen(entry.chat_session_id);
}

function agentStatusOf(entry: ClaudeSessionEntry | undefined): "Running" | "Idle" {
  return entry?.state === "running" ? "Running" : "Idle";
}

function showState(
  sessionId: string,
  workspaceId: string,
  entry: ClaudeSessionEntry | undefined,
): void {
  const needsYou = claudeNeedsYou(entry?.waiting);
  useAppStore.getState().updateChatSession(sessionId, {
    agent_status: agentStatusOf(entry),
    needs_attention: needsYou,
    attention_kind: needsYou ? (entry?.waiting?.reason === "plan" ? "Plan" : "Ask") : null,
  });
  syncWorkspaceTurnStatus(workspaceId);
  clearPromptStartTimeIfWorkspaceIdle(workspaceId);
}

/** A list of chats that was just loaded can be older than what their
 *  terminals have told. */
function correctLoadedChats(state: AppState): void {
  for (const [id, entry] of Object.entries(state.claudeSessions)) {
    const chat = state.sessionsByWorkspace[entry.workspace_id]?.find((c) => c.id === id);
    if (chat && chat.agent_status !== agentStatusOf(entry)) {
      showState(id, entry.workspace_id, entry);
    }
  }
}

/**
 * Tell the rest of the app (sidebar, tabs, tray) what a Claude terminal is
 * doing, through the same fields the other agents use.
 */
export function mirrorClaudeSession(
  sessionId: string,
  before: ClaudeSessionEntry | undefined,
  after: ClaudeSessionEntry | undefined,
): void {
  const workspaceId = (after ?? before)?.workspace_id;
  if (!workspaceId) return;
  const changed =
    !before !== !after ||
    before?.state !== after?.state ||
    before?.waiting?.reason !== after?.waiting?.reason;
  if (!changed) return;

  const s = useAppStore.getState();
  if (s.sessionsByWorkspace[workspaceId]?.some((session) => session.id === sessionId)) {
    showState(sessionId, workspaceId, after);
  } else {
    // The workspace's chats were never loaded: go by its terminals.
    const busy = Object.values(s.claudeSessions).some(
      (entry) => entry.workspace_id === workspaceId && entry.state === "running",
    );
    s.updateWorkspace(workspaceId, { agent_status: busy ? "Running" : "Idle" });
  }

  const finished = after?.waiting?.reason === "done" && before?.waiting?.reason !== "done";
  if (before && after && finished && !isOnScreen(s, after)) s.markWorkspaceAsUnread(workspaceId);
}

/** Sessions of other machines that a list of chats was asked for. */
const looked = new Set<string>();
/** Of the session on screen: its chat and its overview listen to them. */
const KEPT_EVENTS = ["claude-session-chat", "claude-session-overview"];

/**
 * Another machine lists only the chats it shares. When it shares one while
 * its workspace is open here, get that chat, so that it has a tab.
 */
function findSharedChats(state: AppState): void {
  for (const id of looked) if (!state.claudeSessions[id]) looked.delete(id);
  const missing = new Map<string, string[]>();
  for (const [id, { workspace_id: ws, connectionId }] of Object.entries(state.claudeSessions)) {
    // A workspace that was never open loads its chats when it is.
    if (connectionId === null || !state.sessionsLoadedByWorkspace[ws] || looked.has(id)) continue;
    if (state.sessionsByWorkspace[ws]?.some((chat) => chat.id === id)) continue;
    missing.set(ws, [...(missing.get(ws) ?? []), id]);
  }
  for (const [ws, ids] of missing) {
    ids.forEach((id) => looked.add(id));
    listChatSessions(ws).then(
      (listed) => {
        const now = useAppStore.getState();
        const known = now.sessionsByWorkspace[ws] ?? [];
        const found = listed.filter(
          ({ id }) =>
            ids.includes(id) && now.claudeSessions[id] && !known.some((chat) => chat.id === id),
        );
        for (const { id } of listed) looked.delete(id);
        if (found.length === 0) return;
        // Also selects one when no tab was there.
        now.setSessionsForWorkspace(ws, [...known, ...found]);
        for (const { id } of found) showState(id, ws, now.claudeSessions[id]);
      },
      (error) => {
        ids.forEach((id) => looked.delete(id));
        console.error("Failed to load the shared sessions:", error);
      },
    );
  }
}

function applyChange(payload: ClaudeSessionChanged): void {
  useAppStore.getState().applyClaudeSessionChanged(payload);
  if (payload.state !== undefined || payload.shared) return;
  // The other machine stopped sharing it, so its tab goes too.
  const { chat_session_id: id, workspace_id: ws } = payload;
  const s = useAppStore.getState();
  const chat = s.sessionsByWorkspace[ws]?.find((c) => c.id === id);
  if (s.claudeSessionEnds[id]?.kind !== "unshared" || !chat) return;
  s.removeChatSession(id);
  if (s.selectedWorkspaceId === ws) {
    s.addToast(i18n.t("chat:claude_share_ended", { name: sessionNameIn(s, chat.workspace_id, chat.id) }));
  }
}

async function loadSessions(connectionId: string | null): Promise<void> {
  try {
    const sessions = await listClaudeSessions(connectionId);
    const state = useAppStore.getState();
    if (connectionId && !state.activeRemoteIds.includes(connectionId)) return;
    state.replaceClaudeSessions(connectionId, sessions);
  } catch (error) {
    // A paired machine with an older version has no such sessions.
    if (!connectionId) console.error("Failed to list Claude sessions:", error);
  }
}

/** App-level: keeps `claudeSessions` in step with every machine. */
export function useClaudeSessionSync(): void {
  useEffect(() => {
    const unsubscribe = useAppStore.subscribe((state, previous) => {
      if (state.claudeSessions !== previous.claudeSessions) {
        const ids = new Set([
          ...Object.keys(state.claudeSessions),
          ...Object.keys(previous.claudeSessions),
        ]);
        for (const id of ids) {
          const before = previous.claudeSessions[id];
          const after = state.claudeSessions[id];
          if (before !== after) mirrorClaudeSession(id, before, after);
        }
      }
      if (
        state.claudeSessions !== previous.claudeSessions ||
        state.selectedWorkspaceId !== previous.selectedWorkspaceId ||
        state.selectedSessionIdByWorkspaceId !== previous.selectedSessionIdByWorkspaceId
      ) {
        markSeen();
      }
      if (state.sessionsByWorkspace !== previous.sessionsByWorkspace) correctLoadedChats(state);
      if (
        state.claudeSessions !== previous.claudeSessions ||
        state.sessionsByWorkspace !== previous.sessionsByWorkspace
      ) {
        findSharedChats(state);
      }
      if (state.activeRemoteIds !== previous.activeRemoteIds) {
        for (const id of state.activeRemoteIds) {
          if (!previous.activeRemoteIds.includes(id)) void loadSessions(id);
        }
      }
    });

    window.addEventListener("focus", markSeen);

    const listeners = [
      listen<ClaudeSessionChanged>("claude-session-changed", (event) =>
        applyChange(event.payload),
      ),
      listen<ClaudeSignInStatus>("claude-sign-in-changed", (event) =>
        useAppStore.getState().setClaudeSignIn(event.payload),
      ),
      // Here and not where it was started: the person may have left that place.
      listen<{ line: string }>("auth://login-progress", (event) => {
        const { claudeLogin, setClaudeLogin } = useAppStore.getState();
        const manualUrl = authUrlIn(event.payload.line);
        if (claudeLogin && !claudeLogin.manualUrl && manualUrl) setClaudeLogin({ manualUrl });
      }),
      listen<{ success: boolean }>("auth://login-complete", (event) => {
        const { claudeLogin, setClaudeLogin, retrySignedOut } = useAppStore.getState();
        // An extra account signed in: that changes nothing for the others.
        if (!claudeLogin) return;
        setClaudeLogin(null);
        if (event.payload.success) retrySignedOut();
      }),
      // This window missed some of a machine's events.
      sharedListen<{ connection_id: string }>("remote-events-lost", (event) =>
        void loadSessions(event.payload.connection_id),
      ),
      // What the session that is shown listens to, kept for the next one.
      ...KEPT_EVENTS.map((name) => sharedListen(name, () => {})),
      // There are none in a plain web page.
      listenToDraggedFiles(() => {}).catch(() => () => {}),
    ];

    getClaudeSignIn()
      .then((status) => useAppStore.getState().loadClaudeSignIn(status))
      .catch((error) => console.error("Failed to load how Claude signs in:", error));

    void loadSessions(null);
    for (const id of useAppStore.getState().activeRemoteIds) void loadSessions(id);
    getCoworkIdentity()
      .then((identity) => {
        if (identity) useAppStore.getState().setCoworkIdentity(identity);
      })
      .catch((error) => console.error("Failed to load the name others see:", error));

    return () => {
      unsubscribe();
      window.removeEventListener("focus", markSeen);
      for (const listener of listeners) void listener.then((unlisten) => unlisten());
    };
  }, []);
}
