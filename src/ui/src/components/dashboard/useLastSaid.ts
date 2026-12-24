import { useTranslation } from "react-i18next";
import { usePacedStore } from "../../hooks/usePacedStore";
import { parseChatTimestamp } from "../../utils/parseChatTimestamp";
import { clippedMarkdownPreview } from "../../utils/markdownPreview";

interface Said {
  /** Empty when nobody can tell who said it. */
  by: string;
  text: string;
}

const ROLE_KEY = {
  User: "dashboard_role_user",
  Assistant: "dashboard_role_assistant",
  System: "dashboard_role_system",
} as const;

/** The last thing said in a workspace. Of a native Claude session that is what
 *  was last sent to it, because only Claude has the answers. */
export function useLastSaid(workspaceId: string): Said | null {
  const { t } = useTranslation();
  // The selected session's latest message once one arrives this run;
  // otherwise the workspace's last message from startup.
  const message = usePacedStore((s) => {
    const sessionId = s.selectedSessionIdByWorkspaceId[workspaceId];
    return (sessionId ? s.lastMessages[sessionId] : undefined) ?? s.lastMessages[workspaceId];
  });
  const prompt = usePacedStore((s) => s.claudeLastPrompts[workspaceId]);
  const me = usePacedStore((s) => s.coworkIdentity?.name);

  // A workspace can have both kinds of session.
  if (prompt && !(parseChatTimestamp(message?.created_at) > prompt.sent_at_ms)) {
    const isMine = prompt.name !== "" && prompt.name === me;
    return { by: isMine ? t(ROLE_KEY.User) : prompt.name, text: clippedMarkdownPreview(prompt.text) };
  }
  return message
    ? { by: t(ROLE_KEY[message.role]), text: clippedMarkdownPreview(message.content) }
    : null;
}
