import { sendChatMessage } from "../../services/tauri";
import { remoteConnectionForSession, viaSession } from "../../services/tauri/remoteRouting";
import type { AttachmentInput } from "../../types/chat";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { THIS_MACHINE } from "../../stores/slices/claudeTeamSlice";
import { useAppStore } from "../../stores/useAppStore";
import { withoutTags } from "../claude-chat/teamTags";
import { extractMentionPaths } from "../chat/queuedMessageEditing";
import { sendAgainAfterBreak } from "./sendAgain";

/** The people of the machine that runs a session: their tags are no files. */
function teamNames(sessionId: string): string[] {
  const s = useAppStore.getState();
  const connection = selectClaudeSession(sessionId)(s)?.connectionId ?? THIS_MACHINE;
  return (s.claudeTeams[connection] ?? []).map(({ name }) => name);
}

/**
 * Have the machine that runs a Claude terminal type a message into it, with
 * the files it mentions and those attached. No model, effort or permissions:
 * those are Claude's own settings.
 */
export function sendClaudePrompt(
  sessionId: string,
  content: string,
  attachments?: AttachmentInput[],
): Promise<void> {
  const paths = [...extractMentionPaths(withoutTags(content, teamNames(sessionId)))];
  const mentions = paths.length > 0 ? paths : undefined;
  const connectionId = remoteConnectionForSession(sessionId);
  const send = () =>
    viaSession<void>(
      sessionId,
      "send_chat_message",
      {
        content,
        // Left out when there are none: older hosts refuse a null here.
        ...(mentions && { mentioned_files: mentions }),
        ...(attachments?.length && { attachments }),
      },
      () =>
        sendChatMessage(
          sessionId,
          content,
          mentions,
          undefined, // permissionLevel
          undefined, // model
          undefined, // fastMode
          undefined, // thinkingEnabled
          undefined, // planMode
          undefined, // effort
          undefined, // chromeEnabled
          undefined, // disable1mContext
          undefined, // backendId
          attachments,
        ),
      connectionId,
    );
  if (!connectionId) return send();
  return sendAgainAfterBreak(sessionId, connectionId, content, send);
}
