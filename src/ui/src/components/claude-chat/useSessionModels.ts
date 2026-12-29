import { useCallback } from "react";
import { getSessionModels } from "../../services/tauri/sessionOffers";
import { modelsKey, type KnownModels } from "../../stores/slices/sessionOffersSlice";
import { useAppStore } from "../../stores/useAppStore";
import type { SessionAgent } from "../../types/claudeSession";

/** Claude Code needs a second or two and a good part of a processor to answer,
 *  the others next to nothing. */
const GOOD_FOR_MS: Record<SessionAgent, number> = {
  claude: 10 * 60_000,
  codex: 5_000,
  antigravity: 60_000,
};

/** Ask the program of the session for its models, unless it said so lately.
 *  Only for a session of this machine. `soon`: nobody has opened the menu yet,
 *  so one that gave no answer is left alone. */
export async function loadSessionModels(
  sessionId: string,
  workspaceId: string,
  agent: SessionAgent,
  soon = false,
): Promise<void> {
  const key = modelsKey(workspaceId, agent);
  const known = useAppStore.getState().sessionModels[key];
  if (known?.loading || (soon && known?.failed)) return;
  if (known && !known.failed && Date.now() - known.atMs < GOOD_FOR_MS[agent]) return;
  const { setSessionModels, setSessionModelChoice } = useAppStore.getState();
  setSessionModels(key, { loading: true });
  try {
    const { models, usual, chosen, agent: holder } = await getSessionModels(sessionId);
    // It was handed over meanwhile.
    if (holder !== agent) return setSessionModels(key, { loading: false });
    setSessionModels(key, { offers: { models, usual }, atMs: Date.now(), loading: false, failed: false });
    setSessionModelChoice(sessionId, agent, chosen);
  } catch (error) {
    console.error("[claude-chat] no models:", error);
    setSessionModels(key, { loading: false, failed: true });
  }
}

/** The models that the session can change to, as far as they are known.
 *  `load` before they are shown. */
export function useSessionModels(
  sessionId: string,
  workspaceId: string,
  agent: SessionAgent,
): { known: KnownModels | undefined; load: (soon?: boolean) => void } {
  const known = useAppStore((s) => s.sessionModels[modelsKey(workspaceId, agent)]);
  const load = useCallback(
    (soon?: boolean) => void loadSessionModels(sessionId, workspaceId, agent, soon),
    [sessionId, workspaceId, agent],
  );
  return { known, load };
}
