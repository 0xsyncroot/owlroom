import { useEffect, useMemo, useRef } from "react";
import { selectClaudeChat } from "../../stores/slices/claudeChatSlice";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { shownChat, type ShownChat } from "./chatState";
import { followClaudeChat, type ChatFollower } from "./followClaudeChat";

/** The conversation of a session, kept up to date while this is mounted.
 *  `reload` gets it anew. */
export function useClaudeChat(sessionId: string): { chat: ShownChat; reload: () => void } {
  const select = useMemo(() => {
    const current = selectClaudeChat(sessionId);
    let shown: ShownChat | null = null;
    return (s: AppState) => (shown = shownChat(shown, current(s)));
  }, [sessionId]);
  const chat = useAppStore(select);
  const follower = useRef<ChatFollower | null>(null);
  useEffect(() => {
    const followed = followClaudeChat(sessionId);
    follower.current = followed;
    return () => {
      followed.stop();
      follower.current = null;
    };
  }, [sessionId]);

  // A new process writes a new record.
  const pty = useAppStore((s) => selectClaudeSession(sessionId)(s)?.pty_id ?? null);
  const known = useRef(pty);
  useEffect(() => {
    if (known.current === pty) return;
    known.current = pty;
    if (pty !== null) follower.current?.reopen();
  }, [pty]);

  return { chat, reload: () => follower.current?.reopen() };
}
