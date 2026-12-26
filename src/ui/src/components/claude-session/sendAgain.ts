import { sendRemoteCommand } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatPage } from "../../types/claudeChat";
import { plain, stillPending } from "../claude-chat/pendingPrompts";
import { errorText } from "./openError";

/** The app connects again by itself. After this the person gets the text
 *  back, before they forget it or close the app. */
const BACK_WITHIN_MS = 2 * 60_000;
const LOOK_EVERY_MS = 500;
const LOOK_AGAIN_MS = 1000;
/** The app hears of a broken line a moment after the call failed. */
const HEARD_WITHIN_MS = 1500;
const ENTRIES = 50;
/** How often to look for a message that was just going in. */
const LOOKS = 5;

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** It did not leave this machine. */
const neverLeft = (error: unknown) => /is not connected$/i.test(errorText(error));
const lineBroke = (error: unknown) =>
  neverLeft(error) || /connection closed|response channel closed/i.test(errorText(error));

/** Until the machine is there again. */
async function isBack(connectionId: string): Promise<boolean> {
  await pause(HEARD_WITHIN_MS);
  const until = Date.now() + BACK_WITHIN_MS;
  while (Date.now() < until) {
    const { activeRemoteIds, reconnectingRemoteIds } = useAppStore.getState();
    if (activeRemoteIds.includes(connectionId)) return true;
    // The person disconnected, or has to pair again.
    if (!reconnectingRemoteIds.includes(connectionId)) return false;
    await pause(LOOK_EVERY_MS);
  }
  return false;
}

/** Also when nothing of the session shows here yet. */
async function look(sessionId: string, connectionId: string): Promise<ClaudeChatPage> {
  const opening = { chat_session_id: sessionId, opening: crypto.randomUUID() };
  const ask = (method: string, params: object) => sendRemoteCommand(connectionId, method, { ...opening, ...params });
  try {
    return (await ask("open_claude_chat", { limit: ENTRIES })) as ClaudeChatPage;
  } finally {
    void ask("leave_claude_chat", {}).catch(() => {});
  }
}

/** Whether the machine has got the message. Null when nobody can tell. */
async function hasArrived(sessionId: string, connectionId: string, text: string, after: string | null) {
  // Commands and files alone leave nothing to know them by.
  if (!text.trim() || /^\s*[/!]/.test(text)) return null;
  const start = plain(text).slice(0, 40);
  const isIt = (one: { text: string }) => plain(one.text).includes(start);
  for (let n = 0; n < LOOKS; n++) {
    const { entries, queued, coming = [] } = await look(sessionId, connectionId);
    if (queued.some(isIt)) return true;
    const { left, arrived } = stillPending([{ id: "sent", text, after }], entries);
    // Without a place to look from it may be an older one with the same words.
    if (arrived.length > 0) return after === null ? null : true;
    // The machine drops what waited there for the broken line. What went in
    // just then shows in the conversation soon.
    if (!coming.some(isIt)) return left.length > 0 ? false : null;
    await pause(LOOK_AGAIN_MS);
  }
  return null;
}

/**
 * Send with `send`, over a line that may break: a message that was lost with
 * it goes again once the machine is back. Rejects like `send` when that takes
 * too long, or when it may have arrived.
 */
export async function sendAgainAfterBreak(
  sessionId: string,
  connectionId: string,
  text: string,
  send: () => Promise<void>,
): Promise<void> {
  const after = useAppStore.getState().claudeChats[sessionId]?.entries.at(-1)?.id ?? null;
  for (;;) {
    try {
      return await send();
    } catch (error) {
      if (!lineBroke(error) || !(await isBack(connectionId))) throw error;
      if (neverLeft(error)) continue;
      const arrived = await hasArrived(sessionId, connectionId, text, after).catch(() => null);
      if (arrived === null) throw error;
      if (arrived) return;
    }
  }
}
