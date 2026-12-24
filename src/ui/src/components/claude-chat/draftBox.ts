import { errorText } from "../claude-session/openError";
import { useAppStore } from "../../stores/useAppStore";

/** The message boxes on screen, by session. */
const boxes = new Map<string, (text: string) => void>();

const inFront = (text: string, now: string) => [text, now].filter(Boolean).join("\n\n");

/** Let `write` take what comes back while a session's box is on screen. */
export function openBox(sessionId: string, write: (change: (now: string) => string) => void) {
  const take = (text: string) => write((now) => inFront(text, now));
  boxes.set(sessionId, take);
  return () => {
    if (boxes.get(sessionId) === take) boxes.delete(sessionId);
  };
}

/**
 * Give back a text that did not reach Claude, in front of what was written
 * since. The person may have gone to another session meanwhile: then it waits
 * in the session's draft, and the session's row says so.
 */
export function giveBack(sessionId: string, text: string, error?: unknown): void {
  const box = boxes.get(sessionId);
  if (box) return box(text);
  const store = useAppStore.getState();
  store.setChatDraft(sessionId, inFront(text, store.chatDrafts[sessionId] ?? ""));
  store.setClaudeNotSent(sessionId, true, error === undefined ? "" : errorText(error));
}
