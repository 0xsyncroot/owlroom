import { useAppStore, type QueuedMessage } from "../../stores/useAppStore";
import { dispatchChatMessage } from "./chatMessageDispatch";

/**
 * Send a message that was just taken out of the queue. When it can't be
 * sent it goes back to its place, marked, and waits there for a person.
 * Rejects with the reason.
 */
export async function sendQueuedMessage(
  sessionId: string,
  message: QueuedMessage,
  index = 0,
): Promise<void> {
  const messageId = crypto.randomUUID();
  const { content, mentionedFiles, attachments } = message;
  try {
    await dispatchChatMessage({ sessionId, content, mentionedFiles, attachments, messageId });
  } catch (error) {
    takeBackChatMessage(sessionId, messageId);
    useAppStore.getState().restoreQueuedMessage(sessionId, message, index);
    throw error;
  }
}

/** The chat showed the message while it was on its way. It's in the queue
 *  again, so it must not look sent as well. */
function takeBackChatMessage(sessionId: string, messageId: string): void {
  useAppStore.setState((s) => {
    const messages = s.chatMessages[sessionId];
    if (!messages?.some((m) => m.id === messageId)) return s;
    const kept = messages.filter((m) => m.id !== messageId);
    const page = s.chatPagination[sessionId];
    const lastMessages = { ...s.lastMessages };
    const last = kept.at(-1);
    if (last) lastMessages[sessionId] = last;
    else delete lastMessages[sessionId];
    return {
      chatMessages: { ...s.chatMessages, [sessionId]: kept },
      lastMessages,
      chatPagination: page
        ? { ...s.chatPagination, [sessionId]: { ...page, totalCount: page.totalCount - 1 } }
        : s.chatPagination,
    };
  });
}
