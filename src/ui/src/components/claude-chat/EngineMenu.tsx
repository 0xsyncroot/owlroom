import type { Ref } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { SessionAgent } from "../../types/claudeSession";
import type { ModelOffer } from "../../types/sessionOffers";
import { subagentModelLabel } from "../../utils/subagentModel";
import { getReasoningLevels } from "../chat/reasoningControls";
import { useWhyNotInClaude } from "../claude-session/runInClaude";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { loadSessionAgents } from "../claude-session/switchAgent";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import { changeModel } from "./changeModel";
import { FooterMenu, type FooterMenuHandle } from "./FooterMenu";
import { effortFor, effortLabel, offerOf } from "./modelOffers";
import { chooseView } from "./sessionView";
import { useAgentItems } from "./useAgentItems";
import { useSessionModels } from "./useSessionModels";
import styles from "./ComposerFooter.module.css";

interface EngineMenuProps {
  sessionId: string;
  workspaceId: string;
  model: string | null;
  effort: string | null;
  modelMenu?: Ref<FooterMenuHandle>;
}

/** Who holds the session, and the model and the effort that it has. */
export function EngineMenu(props: EngineMenuProps) {
  const isRemote = useAppStore(
    (s) => !!s.workspaces.find((w) => w.id === props.workspaceId)?.remote_connection_id,
  );
  const agents = useAgentItems(props.sessionId);
  const holder = useSessionAgent(props.sessionId);
  // Another machine hands its sessions over by itself.
  const choices: ContextMenuItem[] = isRemote ? [] : [...agents, { type: "separator" }];
  const engine = { ...props, isRemote, choices };
  return holder === "claude" ? <ClaudeEngine {...engine} /> : <OtherEngine {...engine} agent={holder} />;
}

interface EngineProps extends EngineMenuProps {
  isRemote: boolean;
  /** The agents, where there is a choice. */
  choices: ContextMenuItem[];
}

/** By the names Claude Code itself knows, for one that does not say what it
 *  has: each is always its newest. */
const FAMILIES = ["opus", "sonnet", "haiku", "fable"] as const;

const note = (label: string): ContextMenuItem => ({ label, disabled: true, onSelect: () => {} });

/** Codex or Antigravity. */
function OtherEngine({ agent, ...props }: EngineProps & { agent: SessionAgent }) {
  const { sessionId, workspaceId, isRemote, choices } = props;
  const { t } = useTranslation("chat");
  const { known, load } = useSessionModels(sessionId, workspaceId, agent);
  const offers = isRemote ? null : (known?.offers ?? null);
  const kept = useAppStore((s) => s.sessionModelChoices[sessionId]);
  const chosen = kept?.agent === agent ? kept : null;
  const model = chosen?.model ?? props.model ?? offers?.usual.model ?? null;
  const offer = offerOf(offers?.models ?? [], model);
  // The name of a model of Antigravity ends with its level.
  const inName = offer && model?.startsWith(`${offer.id}-`) ? model.slice(offer.id.length + 1) : null;
  const effort = chosen?.effort ?? props.effort ?? inName ?? offers?.usual.effort ?? null;

  const why = useWhyNotInClaude(sessionId);
  // One that doesn't run just starts with it.
  const off = why === null || why === "not-running" ? null : t(`model_off_${why}`, { agent: agentName(agent) });
  const choice = (label: string, checked: boolean, one: ModelOffer, level: string | null, about?: string | null): ContextMenuItem => ({
    label,
    checked,
    description: about ?? undefined,
    disabled: off !== null,
    disabledReason: off ?? undefined,
    onSelect: () => {
      if (!checked) void changeModel(sessionId, agent, { model: one.value, effort: level });
    },
  });
  const models: ContextMenuItem[] = offers
    ? [
        { type: "header", label: t("claude_chat_model") },
        ...offers.models.map((one) =>
          choice(
            one.name,
            one === offer,
            one,
            effortFor(one, agent, effort),
            agent === "antigravity" ? one.description : null,
          ),
        ),
        ...(offer && offer.efforts.length > 0
          ? [
              { type: "separator" } as const,
              { type: "header", label: t("claude_chat_effort") } as const,
              ...offer.efforts.map((level) => choice(effortLabel(level), level === effort, offer, level)),
            ]
          : []),
        { type: "separator" },
      ]
    : known?.loading && !isRemote
      ? [note(t("models_loading", { agent: agentName(agent) })), { type: "separator" }]
      : [];
  const items: ContextMenuItem[] = [
    ...choices,
    ...models,
    {
      label: t("agent_model_in_terminal"),
      icon: <Icon name="terminal" />,
      onSelect: () => useAppStore.getState().updateClaudeView(sessionId, (v) => chooseView(v, "terminal")),
    },
  ];
  return (
    <FooterMenu
      ref={props.modelMenu}
      label={choices.length > 0 ? t("agent_change") : t("agent_model_in_terminal")}
      items={items}
      onNear={isRemote ? undefined : () => load(true)}
      onOpen={() => {
        if (isRemote) return;
        void loadSessionAgents(sessionId);
        load();
      }}
    >
      <span className={styles.model}>{agentName(agent)}</span>
      {model && (
        <span className={styles.name} title={model}>
          {offer?.name ?? model}
        </span>
      )}
      {effort && <span>{offer ? effortLabel(effort) : effort}</span>}
    </FooterMenu>
  );
}

/** A choice is typed into Claude Code. */
function ClaudeEngine({ sessionId, workspaceId, model, effort, isRemote, choices, modelMenu }: EngineProps) {
  const { t } = useTranslation("chat");
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const { known, load } = useSessionModels(sessionId, workspaceId, "claude");
  const offers = isRemote ? undefined : known?.offers?.models;
  const offer = offerOf(offers ?? [], model);
  const all = getReasoningLevels(model?.replace(/\[1m\]$/, "") ?? "", "claude");
  const levels = offer?.efforts.length
    ? ["auto", ...offer.efforts].map((id) => ({ id, label: effortLabel(id) }))
    : all;
  const level = effort && (levels.find(({ id }) => id === effort)?.label ?? effort);
  const choice = (label: string, checked: boolean, line: string): ContextMenuItem => ({
    label,
    checked,
    disabled: off !== null,
    disabledReason: off ?? undefined,
    onSelect: () => run(line),
  });
  const inTerminal = (label: string): ContextMenuItem => ({
    label,
    icon: <Icon name="terminal" />,
    disabled: off !== null,
    disabledReason: off ?? undefined,
    onSelect: () => run("/model"),
  });
  const offered = (one: ModelOffer) => choice(one.name, one === offer, `/model ${one.value}`);
  const models: ContextMenuItem[] = offers
    ? [
        ...offers.filter((one) => !one.older).map(offered),
        {
          type: "submenu",
          label: t("claude_chat_more_models"),
          value: offer?.older ? offer.name : undefined,
          children: [
            ...offers.filter((one) => one.older).map(offered),
            ...(offers.some((one) => one.older) ? [{ type: "separator" } as const] : []),
            inTerminal(t("agent_model_in_terminal")),
          ],
        },
      ]
    : !isRemote && (known === undefined || known.loading)
      ? [note(t("models_loading", { agent: agentName("claude") }))]
      : [
          ...FAMILIES.map((family) =>
            choice(effortLabel(family), !!model?.includes(family), `/model ${family}`),
          ),
          inTerminal(t("claude_chat_more_models")),
        ];
  const items: ContextMenuItem[] = [
    ...choices,
    { type: "header", label: t("claude_chat_model") },
    ...models,
    { type: "separator" },
    { type: "header", label: t("claude_chat_effort") },
    ...levels.map(({ id, label }) => choice(label, id === effort, `/effort ${id}`)),
  ];
  return (
    <FooterMenu
      ref={modelMenu}
      label={t(choices.length > 0 ? "agent_change" : "claude_chat_change_model")}
      items={items}
      onNear={isRemote ? undefined : () => load(true)}
      onOpen={() => {
        if (isRemote) return;
        void loadSessionAgents(sessionId);
        load();
      }}
    >
      <span className={styles.model}>
        {offer?.name ?? (model ? subagentModelLabel(model) : agentName("claude"))}
      </span>
      {level && <span>{level}</span>}
    </FooterMenu>
  );
}
