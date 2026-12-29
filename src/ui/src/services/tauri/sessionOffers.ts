import { Channel, invoke } from "@tauri-apps/api/core";
import type { SessionAgent } from "../../types/claudeSession";
import type { CommandShell, ModelChoice, ServerSeen, SessionModels } from "../../types/sessionOffers";
import { sharedCall } from "../../utils/sharedCall";

/** The models of a session of this machine. Its program is started to say so,
 *  which takes a second or two. */
export function getSessionModels(chatSessionId: string): Promise<SessionModels> {
  const args = { chatSessionId };
  return sharedCall("get_session_models", args, () => invoke("get_session_models", args));
}

/** Go on with another model of Codex or Antigravity: it ends the one that
 *  runs, and the next start of the session is with the new one. Fails with
 *  `AGENT_IS_BUSY:…` while it works. */
export function changeSessionModel(
  chatSessionId: string,
  agent: SessionAgent,
  { model, effort }: ModelChoice,
): Promise<void> {
  return invoke("change_session_model", { chatSessionId, agent, model, effort });
}

/** The MCP servers of a session of this machine. `onSeen` gets what is known
 *  until all have answered. */
export function getSessionServers(
  chatSessionId: string,
  onSeen: (servers: ServerSeen[]) => void,
): Promise<ServerSeen[]> {
  const seen = new Channel<ServerSeen[]>();
  seen.onmessage = onSeen;
  return invoke("get_session_servers", { chatSessionId, seen });
}

/** Null for a session that is not Claude's, and except on Windows. */
export function getSessionShell(chatSessionId: string): Promise<CommandShell | null> {
  return invoke("get_session_shell", { chatSessionId });
}
