import { errorText } from "../claude-session/openError";
import { useAppStore } from "../../stores/useAppStore";

/** The message boxes on screen, by session. */
const boxes = new Map<string, (change: (now: string) => string) => void>();

const inFront = (text: string, now: string) => [text, now].filter(Boolean).join("\n\n");

/** Let `write` take what comes back while a session's box is on screen. */
export function openBox(sessionId: string, write: (change: (now: string) => string) => void) {
  // Its own function each time: a box that goes takes only itself away.
  const box = (change: (now: string) => string) => write(change);
  boxes.set(sessionId, box);
  return () => {
    if (boxes.get(sessionId) === box) boxes.delete(sessionId);
  };
}

/** Write the start of a message for the person to go on with, after what is
 *  in the box already. */
export function startMessage(sessionId: string, text: string): void {
  const change = (now: string) => inFront(now, text);
  const box = boxes.get(sessionId);
  if (box) return box(change);
  const store = useAppStore.getState();
  store.setChatDraft(sessionId, change(store.chatDrafts[sessionId] ?? ""));
}

/** Put a text back in front of what was written since, without a word. */
export function putBack(sessionId: string, text: string): void {
  const change = (now: string) => inFront(text, now);
  const box = boxes.get(sessionId);
  if (box) return box(change);
  const store = useAppStore.getState();
  store.setChatDraft(sessionId, change(store.chatDrafts[sessionId] ?? ""));
}

/**
 * Give back a text that did not reach Claude, in front of what was written
 * since. The person may have gone to another session meanwhile: then it waits
 * in the session's draft, and the session's row says so.
 */
export function giveBack(sessionId: string, text: string, error?: unknown): void {
  const box = boxes.get(sessionId);
  if (box) return box((now) => inFront(text, now));
  const store = useAppStore.getState();
  store.setChatDraft(sessionId, inFront(text, store.chatDrafts[sessionId] ?? ""));
  store.setClaudeNotSent(sessionId, true, error === undefined ? "" : errorText(error));
}
