import { invoke } from "@tauri-apps/api/core";
import type { Conversations, Restore, RewindPoints } from "../../types/claudeConversation";

/** The conversations in the folder of a session of this machine, without the
 *  one it has now. */
export function listClaudeConversations(chatSessionId: string): Promise<Conversations> {
  return invoke("list_claude_conversations", { chatSessionId });
}

/** The messages a session of this machine can go back to. */
export function listRewindPoints(chatSessionId: string): Promise<RewindPoints> {
  return invoke("list_claude_rewind_points", { chatSessionId });
}

/** Go back to before the message `point`. Gives back its text, or nothing
 *  when only files went back. Takes a few seconds: Claude's own list in the
 *  terminal does it. */
export function rewindClaudeSession(
  chatSessionId: string,
  point: string,
  restore: Restore,
): Promise<{ text: string }> {
  return invoke("rewind_claude_session", { chatSessionId, point, restore });
}
