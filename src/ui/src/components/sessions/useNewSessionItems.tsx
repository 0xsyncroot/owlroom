import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAppSetting, type PinnedPrompt } from "../../services/tauri";
import { EMPTY_PINNED_PROMPTS, mergePinnedPrompts } from "../../stores/slices/pinnedPromptsSlice";
import { useAppStore } from "../../stores/useAppStore";
import {
  deriveNewChatAgents,
  newChatPinnedPrompts,
  resolveNewChatDefaultModel,
  type NewChatModelChoice,
} from "../chat/newChatMenuModel";
import { useModelRegistry } from "../chat/useModelRegistry";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import { menuOf } from "./menuGroups";

/** The other ways to start a session: another agent, or a pinned prompt that
 *  opens its own. Empty when there is only the plain way. */
export function useNewSessionItems(
  repoId: string | null,
  onAgent: (model: NewChatModelChoice | null) => void,
  onPin: (pin: PinnedPrompt) => Promise<unknown>,
): ContextMenuItem[] {
  const { t } = useTranslation("chat");
  const agentBackends = useAppStore((s) => s.agentBackends);
  const defaultAgentBackendId = useAppStore((s) => s.defaultAgentBackendId);
  const alternativeBackendsEnabled = useAppStore((s) => s.alternativeBackendsEnabled);
  const codexEnabled = useAppStore((s) => s.codexEnabled);
  const antigravityEnabled = useAppStore((s) => s.antigravityEnabled);
  const registry = useModelRegistry();
  const globalPrompts = useAppStore((s) => s.globalPinnedPrompts);
  const repoPrompts = useAppStore((s) =>
    repoId ? (s.repoPinnedPrompts[repoId] ?? EMPTY_PINNED_PROMPTS) : EMPTY_PINNED_PROMPTS,
  );

  // What a plain new session opens on, as the composer reads it.
  const [newChatDefault, setNewChatDefault] = useState<NewChatModelChoice | null>(null);
  useEffect(() => {
    let cancelled = false;
    Promise.all([getAppSetting("default_model"), getAppSetting("default_agent_backend")])
      .then(([model, backend]) => {
        if (!cancelled) setNewChatDefault(resolveNewChatDefaultModel(model, backend));
      })
      .catch((error) => console.error("Failed to load the default model:", error));
    return () => {
      cancelled = true;
    };
  }, []);

  const loadGlobals = useAppStore((s) => s.loadGlobalPinnedPrompts);
  const loadRepo = useAppStore((s) => s.loadRepoPinnedPrompts);
  useEffect(() => {
    loadGlobals().catch((e) => console.error("Failed to load global pinned prompts:", e));
    if (repoId) {
      loadRepo(repoId).catch((e) => console.error("Failed to load repo pinned prompts:", e));
    }
  }, [loadGlobals, loadRepo, repoId]);

  const agents = useMemo(
    () =>
      deriveNewChatAgents({
        agentBackends,
        defaultAgentBackendId,
        alternativeBackendsEnabled,
        codexEnabled,
        antigravityEnabled,
        registry,
        newChatDefault,
      }),
    [
      agentBackends,
      defaultAgentBackendId,
      alternativeBackendsEnabled,
      codexEnabled,
      antigravityEnabled,
      registry,
      newChatDefault,
    ],
  );
  // The default agent is the plain "New session".
  const others = agents.filter((agent) => agent.model !== null);
  const pins = newChatPinnedPrompts(mergePinnedPrompts(repoPrompts, globalPrompts, repoId));
  if (others.length === 0 && pins.length === 0) return [];

  return menuOf(
    others.map((agent) => ({
      label: [agent.label ?? t("new_chat_default_agent"), agent.modelLabel].filter(Boolean).join(" · "),
      icon: <Icon name="sub-agent" />,
      onSelect: () => onAgent(agent.model),
    })),
    pins.map((pin) => ({
      label: pin.display_name,
      icon: <Icon name="pin" />,
      onSelect: () =>
        onPin(pin).then(
          () => {},
          (error: unknown) => {
            console.error("[pinned-prompt] Failed to open the session:", error);
            useAppStore
              .getState()
              .addToast(t("pinned_prompt_launch_failed", { name: pin.display_name }));
          },
        ),
    })),
    [
      {
        label: t("new_chat_agent_settings"),
        icon: <Icon name="settings" />,
        onSelect: () => useAppStore.getState().openSettings("models"),
      },
    ],
  );
}
