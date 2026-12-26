import { useCallback, useEffect, useRef } from "react";
import { useAppStore } from "../../stores/useAppStore";
import type { StoredAttachment } from "../../types/chat";
import type { PendingClaudePrompt } from "../../stores/slices/claudeChatSlice";
import type { ClaudePromptEntry } from "../../types/claudeChat";
import { sendClaudePrompt } from "../claude-session/sendClaudePrompt";
import { untilHandedOver } from "../claude-session/switchAgent";
import type { ShownChat } from "./chatState";
import { isPicture } from "./files/chatFiles";
import { blobOf } from "./files/MessageFiles";
import { knowPicture } from "./files/pictureStore";
import { onTheWay, stillPending } from "./pendingPrompts";
import { callTerminal, isClaudeCommand, menuAfterMs, reasonOver } from "./sessionView";

/** Claude is idle and still has no record of a message: it was swallowed. */
const GIVE_UP_MS = 8000;

/** What is in by then never waited. */
const WAITED_MS = 1500;

/** With `now` Claude takes it at once, instead of after what it is doing. */
export type SendToClaude = (content: string, files?: StoredAttachment[], now?: boolean) => Promise<void>;

/** Claude says that a message waits within this time. */
const QUEUED_WITHIN_MS = 3000;

/** Whether Claude keeps a message for after this turn. When the turn is just
 *  over it takes the message up instead, and must not be stopped then. */
function waitsInQueue(sessionId: string, id: string): Promise<boolean> {
  const look = (): boolean | null => {
    const { claudePendingPrompts, claudeChats } = useAppStore.getState();
    const sent = claudePendingPrompts[sessionId]?.find((p) => p.id === id);
    if (!sent) return false;
    const queued = claudeChats[sessionId]?.queued ?? [];
    return onTheWay([sent], queued).every((m) => m.inQueue) ? true : null;
  };
  return new Promise((resolve) => {
    const over = (waits: boolean) => {
      stop();
      clearTimeout(timer);
      resolve(waits);
    };
    const stop = useAppStore.subscribe(() => {
      const waits = look();
      if (waits !== null) over(waits);
    });
    // Not known, so the turn goes on: "Send now" stays under the message.
    const timer = setTimeout(() => over(false), QUEUED_WITHIN_MS);
    const waits = look();
    if (waits !== null) over(waits);
  });
}

/** The pictures of a message stay the ones that were sent: nothing blinks and
 *  nothing is fetched. */
function keepPictures(sessionId: string, sent: PendingClaudePrompt, entry: ClaudePromptEntry) {
  const files = [...(sent.files ?? [])];
  for (const { name, index } of entry.files ?? []) {
    const at = files.findIndex((file) => file.filename === name && isPicture(file.media_type));
    if (at >= 0) knowPicture(sessionId, entry.id, index, blobOf(files.splice(at, 1)[0]));
  }
}

/**
 * Send messages to a session and look after them until Claude has taken them
 * up: a bubble for each one on its way, and the terminal for a command whose
 * menu only shows there. Rejects when the message did not reach the session.
 */
export function useClaudeSending(
  sessionId: string,
  chat: Pick<ShownChat, "entries" | "queued" | "coming" | "question" | "side">,
  working: boolean,
  interrupt: () => void,
): SendToClaude {
  const isWorking = useRef(working);
  const stop = useRef(interrupt);
  useEffect(() => {
    isWorking.current = working;
    stop.current = interrupt;
  });
  const { entries, queued, coming } = chat;
  // Both stand in the chat, too.
  const asks = chat.question !== null || !!chat.side?.open;
  const last = entries.at(-1)?.id ?? null;
  const pending = useAppStore((s) => s.claudePendingPrompts[sessionId]);
  const command = useAppStore((s) => s.claudeCommands[sessionId]);

  const send = useCallback<SendToClaude>(
    async (content, files, now = false) => {
      const attachments = files?.length
        ? files.map(({ filename, media_type, data_base64 }) => ({ filename, media_type, data_base64 }))
        : undefined;
      const store = useAppStore.getState();
      const after = store.claudeChats[sessionId]?.entries.at(-1)?.id ?? null;
      if (isClaudeCommand(content)) {
        await untilHandedOver(sessionId);
        const began = performance.now();
        await sendClaudePrompt(sessionId, content, attachments);
        const waited = performance.now() - began > WAITED_MS;
        const now = useAppStore.getState().claudeChats[sessionId]?.entries.at(-1)?.id ?? null;
        store.setClaudeCommand(sessionId, { after: waited ? now : after, menuAfterMs: menuAfterMs(content) });
        return;
      }
      const id = crypto.randomUUID();
      const others = () => useAppStore.getState().claudePendingPrompts[sessionId] ?? [];
      if (content.trim() || attachments) {
        const sent = { id, text: content, after, sending: true, ...(attachments && { files }) };
        store.setClaudePendingPrompts(sessionId, [...others(), sent]);
      }
      try {
        await untilHandedOver(sessionId);
        await sendClaudePrompt(sessionId, content, attachments);
      } catch (error) {
        store.setClaudePendingPrompts(sessionId, others().filter((p) => p.id !== id));
        throw error;
      }
      const isIn = (p: PendingClaudePrompt) => (p.id === id ? { ...p, sending: false } : p);
      store.setClaudePendingPrompts(sessionId, others().map(isIn));
      if (now && isWorking.current && (await waitsInQueue(sessionId, id))) stop.current();
    },
    [sessionId],
  );

  useEffect(() => {
    if (!pending?.length) return;
    const { setClaudePendingPrompts } = useAppStore.getState();
    const { left, arrived } = stillPending(pending, entries);
    for (const [sent, entry] of arrived) keepPictures(sessionId, sent, entry);
    if (left !== pending) {
      setClaudePendingPrompts(sessionId, left);
      return;
    }
    if (working || queued.length > 0 || coming.length > 0 || pending.some((p) => p.sending)) return;
    const timer = setTimeout(() => setClaudePendingPrompts(sessionId, []), GIVE_UP_MS);
    return () => clearTimeout(timer);
  }, [pending, entries, queued, coming, working, sessionId]);

  useEffect(() => {
    if (!command) return;
    const { updateClaudeView, setClaudeCommand } = useAppStore.getState();
    // What it asks is in a dialog above the chat, a side question in a card.
    if (working || asks || last !== command.after) {
      updateClaudeView(sessionId, (view) => reasonOver(view, "command"));
      setClaudeCommand(sessionId, null);
      return;
    }
    const timer = setTimeout(
      () => updateClaudeView(sessionId, (view) => callTerminal(view, "command")),
      command.menuAfterMs,
    );
    return () => clearTimeout(timer);
  }, [command, working, asks, last, sessionId]);

  return send;
}
