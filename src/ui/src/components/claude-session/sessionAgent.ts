import { selectSessionAgent } from "../../stores/slices/sessionAgentsSlice";
import { useAppStore } from "../../stores/useAppStore";
import type { SessionAgent } from "../../types/claudeSession";

/** In the order they are offered. */
export const SESSION_AGENTS: readonly SessionAgent[] = ["claude", "codex", "antigravity"];

const NAMES: Record<SessionAgent, string> = {
  claude: "Claude",
  codex: "Codex",
  antigravity: "Antigravity",
};

export const agentName = (agent: SessionAgent): string => NAMES[agent];

/** The id in a note of the conversation. A newer host may know more agents. */
export function agentNamed(id: string): string {
  return id in NAMES ? NAMES[id as SessionAgent] : id;
}

/** Who holds the session, also while nothing runs. */
export function useSessionAgent(sessionId: string | null): SessionAgent {
  return useAppStore(selectSessionAgent(sessionId));
}

/** The name of who holds the session, for a text that is not on screen yet. */
export function holderName(sessionId: string): string {
  return agentName(selectSessionAgent(sessionId)(useAppStore.getState()));
}
