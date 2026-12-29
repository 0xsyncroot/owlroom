import type { SessionAgent } from "../../types/claudeSession";
import type { ModelOffer } from "../../types/sessionOffers";
import { CLAUDE_EFFORT_LEVELS } from "../chat/reasoningControls";

const plain = (id: string) => id.toLowerCase().replace(/\[[^\]]*\]$/, "").replace(/-\d{8}$/, "");

/** The offer behind the model that a conversation names. */
export function offerOf(models: readonly ModelOffer[], model: string | null): ModelOffer | undefined {
  if (!model) return undefined;
  return (
    models.find((one) => one.id === model) ??
    models.find((one) => plain(one.id) === plain(model)) ??
    // Antigravity has a model for each level: `gemini-4-neon-high`.
    models.find((one) => one.efforts.some((level) => `${one.id}-${level}` === model))
  );
}

/** How much `offer` thinks when a session changes to it: as before where it
 *  can. Null leaves it to the program. */
export function effortFor(offer: ModelOffer, agent: SessionAgent, before: string | null): string | null {
  if (before && offer.efforts.includes(before)) return before;
  // The others have a level of their own. Antigravity has to be told one.
  if (agent !== "antigravity" || offer.efforts.length === 0) return null;
  return ["high", "medium"].find((level) => offer.efforts.includes(level)) ?? offer.efforts[0];
}

export function effortLabel(level: string): string {
  const known = CLAUDE_EFFORT_LEVELS.find(({ id }) => id === level)?.label;
  return known ?? level.charAt(0).toUpperCase() + level.slice(1);
}
