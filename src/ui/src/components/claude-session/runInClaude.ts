import { useAppStore } from "../../stores/useAppStore";
import type { AppState } from "../../stores/useAppStore";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { menuAfterMs } from "../claude-chat/sessionView";
import { claudeNeedsYou } from "./claudeStatus";
import { sendClaudePrompt } from "./sendClaudePrompt";

export type NotInClaude = "not-running" | "working" | "asks" | null;

function whyNot(s: AppState, sessionId: string): NotInClaude {
  const session = selectClaudeSession(sessionId)(s);
  const chat = s.claudeChats[sessionId];
  if (!session || s.claudeSessionEnds[sessionId]) return "not-running";
  if (claudeNeedsYou(session.waiting) || chat?.ask || chat?.question) return "asks";
  return session.state === "running" ? "working" : null;
}

/** Why a command of Claude's own can't run in a session now, or null. */
export const useWhyNotInClaude = (sessionId: string): NotInClaude =>
  useAppStore((s) => whyNot(s, sessionId));

export const useCanRunInClaude = (sessionId: string): boolean =>
  useWhyNotInClaude(sessionId) === null;

/** Run a command such as `/tasks` as if it was typed. The terminal comes up
 *  when the command opens something there. Rejects when it did not arrive. */
export async function runInClaude(sessionId: string, command: string): Promise<void> {
  const store = useAppStore.getState();
  if (whyNot(store, sessionId)) throw new Error("Claude can't take a command now");
  const after = store.claudeChats[sessionId]?.entries.at(-1)?.id ?? null;
  await sendClaudePrompt(sessionId, command);
  store.setClaudeCommand(sessionId, { after, menuAfterMs: menuAfterMs(command) });
}
