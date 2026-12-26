import { useTranslation } from "react-i18next";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { subagentModelLabel } from "../../utils/subagentModel";
import { getReasoningLevels } from "../chat/reasoningControls";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import type { SessionAgent } from "../../types/claudeSession";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { loadSessionAgents } from "../claude-session/switchAgent";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import { ContextMeter } from "./ContextMeter";
import { FooterMenu } from "./FooterMenu";
import { PlaceMenus } from "./PlaceMenus";
import { chooseView } from "./sessionView";
import { useAgentItems } from "./useAgentItems";
import { usePermissionMode } from "./usePermissionMode";
import styles from "./ComposerFooter.module.css";

interface ComposerFooterProps {
  sessionId: string;
  workspaceId: string;
  model: string | null;
  effort: string | null;
}

/** By the names Claude Code itself knows, so each is always its newest. */
const FAMILIES = ["opus", "sonnet", "haiku", "fable"] as const;

/** Who holds the session, and the model and the effort that it has. */
function Engine(props: ComposerFooterProps) {
  const isRemote = useAppStore(
    (s) => !!s.workspaces.find((w) => w.id === props.workspaceId)?.remote_connection_id,
  );
  const agents = useAgentItems(props.sessionId);
  const holder = useSessionAgent(props.sessionId);
  // Another machine hands its sessions over by itself.
  const choices: ContextMenuItem[] = isRemote ? [] : [...agents, { type: "separator" }];
  const engine = {
    ...props,
    choices,
    onOpen: () => {
      if (!isRemote) void loadSessionAgents(props.sessionId);
    },
  };
  return holder === "claude" ? <ClaudeEngine {...engine} /> : <OtherEngine {...engine} agent={holder} />;
}

interface EngineProps extends ComposerFooterProps {
  /** The agents, where there is a choice. */
  choices: ContextMenuItem[];
  onOpen: () => void;
}

/** Another agent than Claude: its model is chosen in its own terminal. */
function OtherEngine({ sessionId, model, effort, choices, onOpen, agent }: EngineProps & { agent: SessionAgent }) {
  const { t } = useTranslation("chat");
  const items: ContextMenuItem[] = [
    ...choices,
    {
      label: t("agent_model_in_terminal"),
      icon: <Icon name="terminal" />,
      onSelect: () => useAppStore.getState().updateClaudeView(sessionId, (v) => chooseView(v, "terminal")),
    },
  ];
  const label = choices.length > 0 ? t("agent_change") : t("agent_model_in_terminal");
  return (
    <FooterMenu label={label} items={items} onOpen={onOpen}>
      <span className={styles.model}>{agentName(agent)}</span>
      {model && (
        <span className={styles.name} title={model}>
          {model}
        </span>
      )}
      {effort && <span>{effort}</span>}
    </FooterMenu>
  );
}

/** A choice is typed into Claude Code. */
function ClaudeEngine({ sessionId, workspaceId, model, effort, choices, onOpen }: EngineProps) {
  const { t } = useTranslation("chat");
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const levels = getReasoningLevels(model?.replace(/\[1m\]$/, "") ?? "", "claude");
  const level = effort && (levels.find(({ id }) => id === effort)?.label ?? effort);
  const choice = (label: string, checked: boolean, line: string): ContextMenuItem => ({
    label,
    checked,
    disabled: off !== null,
    disabledReason: off ?? undefined,
    onSelect: () => run(line),
  });
  const items: ContextMenuItem[] = [
    ...choices,
    { type: "header", label: t("claude_chat_model") },
    ...FAMILIES.map((family) =>
      choice(family[0].toUpperCase() + family.slice(1), !!model?.includes(family), `/model ${family}`),
    ),
    {
      label: t("claude_chat_more_models"),
      icon: <Icon name="terminal" />,
      disabled: off !== null,
      disabledReason: off ?? undefined,
      onSelect: () => run("/model"),
    },
    { type: "separator" },
    { type: "header", label: t("claude_chat_effort") },
    ...levels.map(({ id, label }) => choice(label, id === effort, `/effort ${id}`)),
  ];
  return (
    <FooterMenu
      label={t(choices.length > 0 ? "agent_change" : "claude_chat_change_model")}
      items={items}
      onOpen={onOpen}
    >
      <span className={styles.model}>{model ? subagentModelLabel(model) : agentName("claude")}</span>
      {level && <span>{level}</span>}
    </FooterMenu>
  );
}

/** How much Claude asks, when it isn't what the session was started with: the
 *  answers differ then, and the terminal shows it all the time too. */
function Mode({ sessionId, workspaceId }: ComposerFooterProps) {
  const { t } = useTranslation("chat");
  const { off } = useClaudeCommand(workspaceId, sessionId);
  const mode = usePermissionMode(sessionId, off);
  const usual = useAppStore((s) => {
    const started = selectClaudeSession(sessionId)(s)?.permission_mode;
    return s.claudeChats[sessionId]?.permission_mode === (started === "bypass" ? "bypassPermissions" : "default");
  });
  if (usual || mode?.type !== "submenu" || !mode.value) return null;
  return (
    <FooterMenu label={t("mode_label")} items={mode.children}>
      <span className={styles.model}>{mode.value}</span>
    </FooterMenu>
  );
}

/** Under the message box: where Claude works, and with what. */
export function ComposerFooter(props: ComposerFooterProps) {
  const { sessionId, workspaceId } = props;
  // What asks only Claude Code is not there for another agent.
  const isClaude = useSessionAgent(sessionId) === "claude";
  return (
    <div className={styles.footer}>
      <span className={styles.place}>
        <PlaceMenus sessionId={sessionId} workspaceId={workspaceId} />
      </span>
      <span className={styles.menus}>
        {isClaude && <Mode {...props} />}
        <Engine {...props} />
        {isClaude && <ContextMeter key={sessionId} sessionId={sessionId} workspaceId={workspaceId} />}
      </span>
    </div>
  );
}
