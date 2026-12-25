import { useTranslation } from "react-i18next";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { subagentModelLabel } from "../../utils/subagentModel";
import { getReasoningLevels } from "../chat/reasoningControls";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import { ContextMeter } from "./ContextMeter";
import { FooterMenu } from "./FooterMenu";
import { PlaceMenus } from "./PlaceMenus";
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

/** The model and the effort of a session. A choice is typed into Claude Code. */
function Engine({ sessionId, workspaceId, model, effort }: ComposerFooterProps) {
  const { t } = useTranslation("chat");
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const levels = getReasoningLevels(model?.replace(/\[1m\]$/, "") ?? "", "claude");
  const level = effort && (levels.find(({ id }) => id === effort)?.label ?? effort);
  if (!model && !effort) return null;
  const choice = (label: string, checked: boolean, line: string): ContextMenuItem => ({
    label,
    checked,
    disabled: off !== null,
    disabledReason: off ?? undefined,
    onSelect: () => run(line),
  });
  const items: ContextMenuItem[] = [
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
    <FooterMenu label={t("claude_chat_change_model")} items={items}>
      {model && <span className={styles.model}>{subagentModelLabel(model)}</span>}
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
  return (
    <div className={styles.footer}>
      <span className={styles.place}>
        <PlaceMenus sessionId={sessionId} workspaceId={workspaceId} />
      </span>
      <span className={styles.menus}>
        <Mode {...props} />
        <Engine {...props} />
        <ContextMeter key={sessionId} sessionId={sessionId} workspaceId={workspaceId} />
      </span>
    </div>
  );
}
