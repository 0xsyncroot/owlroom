import i18n from "../../i18n";
import { changeSessionModel } from "../../services/tauri/sessionOffers";
import { useAppStore } from "../../stores/useAppStore";
import type { SessionAgent } from "../../types/claudeSession";
import type { ModelChoice } from "../../types/sessionOffers";
import { errorText } from "../claude-session/openError";
import { restartClaudeSession } from "../claude-session/restartClaudeSession";
import { agentName } from "../claude-session/sessionAgent";

/** Let Codex or Antigravity go on with another model. Neither takes one while
 *  it runs, except in its own menu: it starts again in the same conversation. */
export async function changeModel(
  sessionId: string,
  agent: SessionAgent,
  choice: ModelChoice,
): Promise<void> {
  if (useAppStore.getState().claudeRestarting[sessionId]) return;
  try {
    await restartClaudeSession(sessionId, () => changeSessionModel(sessionId, agent, choice));
    useAppStore.getState().setSessionModelChoice(sessionId, agent, choice);
  } catch (error) {
    console.error("[claude-chat] the model was not changed:", error);
    const text = errorText(error);
    const { addToast } = useAppStore.getState();
    const name = agentName(agent);
    addToast(
      text.startsWith("AGENT_IS_BUSY")
        ? i18n.t("chat:model_off_working", { agent: name })
        : i18n.t("chat:model_not_changed", { agent: name, why: text }),
    );
  }
}
