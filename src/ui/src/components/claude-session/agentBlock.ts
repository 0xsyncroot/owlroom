import type { TFunction } from "i18next";
import type { SessionAgentBlock } from "../../types/claudeSession";

const WHY = {
  AGENT_LEADS_SESSIONS: "agent_leads",
  AGENT_NEEDS_FULL_ACCESS: "agent_limited_permissions",
  AGENT_NEEDS_TRUSTED_CODE: "agent_fork_first",
} as const satisfies Record<SessionAgentBlock, string>;

export const isBlock = (text: string): text is SessionAgentBlock => text in WHY;

/** Why the session has to stay with Claude. A newer host may know other
 *  reasons. */
export function blockText(t: TFunction<"chat">, why: SessionAgentBlock): string {
  return isBlock(why) ? t(WHY[why]) : why;
}
