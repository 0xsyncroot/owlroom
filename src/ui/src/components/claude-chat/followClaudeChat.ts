import { leaveClaudeChat, loadClaudeChat, openClaudeChat } from "../../services/tauri/claudeChat";
import { remoteConnectionForSession } from "../../services/tauri/remoteRouting";
import { sharedListen } from "../../services/tauri/sharedListen";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatChanged } from "../../types/claudeChat";
import { isMissingOnHost } from "../claude-session/openError";
import { EMPTY_CHAT, shortened, takeEvent, takeOlder, takePage, type ClaudeChatState } from "./chatState";

const PAGE = 80;
/** So that what came while the person was away joins what they were reading. */
const LONG_PAGE = 500;
const KEPT_OFF_SCREEN = 2 * PAGE;
/** Between two tries when a page keeps missing something. */
const AGAIN_DELAY_MS = 500;

/** The page belongs to a conversation, or an entry, that is no more. */
const CHAT_CHANGED = "CHAT_CHANGED";

export interface ChatFollower {
  /** Get the end of the conversation anew. */
  reopen: () => void;
  stop: () => void;
}

/** The followers of the sessions on screen. */
const following = new Map<string, ChatFollower>();

/** Also when nothing is left of the chat: the person goes back to there. */
const readsOlder = (sessionId: string) => !!useAppStore.getState().claudePlaces[sessionId]?.turn;

/** Keep `claudeChats[sessionId]` in step with the session until `stop`. */
export function followClaudeChat(sessionId: string): ChatFollower {
  const update = useAppStore.getState().updateClaudeChat;
  let stopped = false;
  let opening = false;
  let openAgain = false;
  /** The opens whose changes the host may still send. */
  const openings = new Set<string>();
  let waiting: ClaudeChatChanged[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;

  const open = async (): Promise<void> => {
    if (stopped) return;
    if (opening) {
      openAgain = true;
      return;
    }
    opening = true;
    openAgain = false;
    clearTimeout(timer);
    waiting = [];
    let again = false;
    const id = crypto.randomUUID();
    openings.add(id);
    try {
      const page = await openClaudeChat(sessionId, readsOlder(sessionId) ? LONG_PAGE : PAGE, id);
      if (stopped) {
        // An older host leaves by viewer, and so would end the newer follower.
        if (!following.has(sessionId)) leave(id);
        return;
      }
      // An open replaces the one before it.
      openings.clear();
      openings.add(id);
      update(sessionId, (before) => {
        const taken = takePage(before, page, waiting);
        again = taken.again;
        return taken.chat;
      });
    } catch (error) {
      if (stopped) return;
      const missing = isMissingOnHost(error);
      if (!missing) console.error("Failed to open the chat of a session:", error);
      update(sessionId, (before) => ({
        ...(before ?? EMPTY_CHAT),
        status: missing ? "missing" : "failed",
      }));
    } finally {
      opening = false;
    }
    if (openAgain) void open();
    else if (again) timer = setTimeout(() => void open(), AGAIN_DELAY_MS);
  };

  const leave = (id: string) => void leaveClaudeChat(sessionId, id).catch(() => {});

  const take = (event: ClaudeChatChanged) => {
    if (event.chat_session_id !== sessionId) return;
    // Two machines can hold copies of one database, and so the same ids.
    if ((event.remote_connection_id ?? null) !== remoteConnectionForSession(sessionId)) return;
    if (opening) {
      waiting.push(event);
      return;
    }
    let again = false;
    update(sessionId, (before) => {
      if (before?.status !== "ready") return before ?? EMPTY_CHAT;
      const taken = takeEvent(before, event);
      again = taken.again;
      return taken.chat;
    });
    if (again) void open();
  };

  const listeners = Promise.all([
    sharedListen<ClaudeChatChanged>("claude-session-chat", (event) => take(event.payload)),
    sharedListen<{ connection_id: string }>("remote-events-lost", (event) => {
      if (event.payload.connection_id === remoteConnectionForSession(sessionId)) void open();
    }),
  ]);
  void listeners.then(() => open());

  const follower: ChatFollower = {
    reopen: () => void open(),
    stop: () => {
      stopped = true;
      if (following.get(sessionId) === follower) following.delete(sessionId);
      clearTimeout(timer);
      void listeners.then((all) => all.forEach((unlisten) => unlisten()));
      openings.forEach(leave);
      const store = useAppStore.getState();
      const { turn } = store.claudePlaces[sessionId] ?? {};
      const cut = (before: ClaudeChatState = EMPTY_CHAT) => {
        // Not less than from where the person reads on.
        const at = turn ? before.entries.findIndex((e) => e.id === turn.id) : -1;
        const wanted = at < 0 ? 0 : before.entries.length - at + PAGE;
        return shortened(before, Math.max(KEPT_OFF_SCREEN, wanted));
      };
      store.closeClaudeChat(sessionId, cut, (id) => following.has(id));
    },
  };
  following.set(sessionId, follower);
  return follower;
}

/** Sessions whose older entries are on their way. */
const loading = new Set<string>();

/** Load the entries before the first one. */
export async function loadOlderEntries(sessionId: string): Promise<void> {
  const chat = useAppStore.getState().claudeChats[sessionId];
  const first = chat?.entries[0];
  if (!first || !chat.hasMore || loading.has(sessionId)) return;
  loading.add(sessionId);
  try {
    const older = await loadClaudeChat(sessionId, chat.epoch, first.id, PAGE);
    useAppStore
      .getState()
      .updateClaudeChat(sessionId, (now) => takeOlder(now ?? EMPTY_CHAT, chat.epoch, older));
  } catch (error) {
    if (!String(error).includes(CHAT_CHANGED)) throw error;
    // What was loaded before may be gone as well: begin with the new end.
    useAppStore
      .getState()
      .updateClaudeChat(sessionId, (now) => ({ ...(now ?? EMPTY_CHAT), epoch: EMPTY_CHAT.epoch }));
    following.get(sessionId)?.reopen();
  } finally {
    loading.delete(sessionId);
  }
}
