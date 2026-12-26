import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { blockText } from "../claude-session/agentBlock";
import { agentName, SESSION_AGENTS, useSessionAgent } from "../claude-session/sessionAgent";
import { switchAgent } from "../claude-session/switchAgent";
import type { ContextMenuItem } from "../shared/ContextMenu";

/** Who can hold a session of this machine, to choose from. */
export function useAgentItems(sessionId: string): ContextMenuItem[] {
  const { t } = useTranslation("chat");
  const holder = useSessionAgent(sessionId);
  const known = useAppStore((s) => s.sessionAgents[sessionId]?.agents);
  return [
    { type: "header", label: t("agent_group"), group: true },
    ...SESSION_AGENTS.map((agent): ContextMenuItem => {
      const choice = known?.find((one) => one.agent === agent);
      const why = agent !== holder && choice?.blocked ? blockText(t, choice.blocked) : null;
      return {
        label: agentName(agent),
        checked: agent === holder,
        description: why ?? (choice?.installed === false ? t("agent_not_installed") : undefined),
        // Not one that isn't installed: it may be by now, and a click tells how.
        disabled: why !== null,
        disabledReason: why ?? undefined,
        onSelect: () => {
          void switchAgent(sessionId, agent);
        },
      };
    }),
  ];
}
