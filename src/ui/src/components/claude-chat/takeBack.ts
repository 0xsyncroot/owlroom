import i18n from "../../i18n";
import { takeBackClaudeMessage } from "../../services/tauri/claudeChat";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { errorText } from "../claude-session/openError";
import { ownViewerId } from "../claude-session/people";
import { giveBack } from "./draftBox";
import { onTheWay, type OnItsWay } from "./pendingPrompts";
import { forPeople } from "./teamTags";

/** Whether this person may take the message back: Claude has not read it, and
 *  it is theirs or it waits on their own machine. */
export function mayTakeBack(message: OnItsWay, isHost: boolean): boolean {
  return (message.inQueue || !!message.held) && message.from === null && (!!message.own || isHost);
}

/** The newest message of this person that Claude has not read. */
export function lastWaiting(sessionId: string): OnItsWay | null {
  const s = useAppStore.getState();
  const chat = s.claudeChats[sessionId];
  const session = selectClaudeSession(sessionId)(s);
  if (!chat || !session) return null;
  const pending = s.claudePendingPrompts[sessionId] ?? [];
  const waiting = onTheWay(pending, chat.queued, chat.coming, ownViewerId(s, session));
  return waiting.findLast((message) => message.own && mayTakeBack(message, false)) ?? null;
}

const running = new Set<string>();

/**
 * Take a message out of Claude's queue, with `edit` back into the message
 * box. Resolves to whether Claude gave it back; a person is told why not.
 */
export async function takeBack(
  sessionId: string,
  message: OnItsWay,
  edit: boolean,
  names: readonly string[],
): Promise<boolean> {
  if (running.has(sessionId)) return false;
  running.add(sessionId);
  try {
    const { text, not_sent } = await takeBackClaudeMessage(sessionId, message.asQueued ?? message.text);
    const store = useAppStore.getState();
    const pending = store.claudePendingPrompts[sessionId] ?? [];
    store.setClaudePendingPrompts(
      sessionId,
      pending.filter(({ id }) => id !== message.pendingId),
    );
    if (edit) {
      if (message.files?.length) {
        const now = store.pendingAttachmentsBySession[sessionId] ?? [];
        store.setPendingAttachmentsForSession(sessionId, [...message.files, ...now]);
      }
      // As typed: Claude has the paths of the files in it.
      giveBack(sessionId, forPeople(message.files ? message.text : text, names));
    }
    if (not_sent.length > 0) {
      giveBack(sessionId, forPeople(not_sent.join("\n\n"), names));
      store.addToast(i18n.t("chat:claude_chat_not_queued_again"));
    }
    return true;
  } catch (error) {
    useAppStore.getState().addToast(errorText(error));
    return false;
  } finally {
    running.delete(sessionId);
  }
}
