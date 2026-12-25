import { useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { subagentModelLabel } from "../../utils/subagentModel";
import { getReasoningLevels } from "../chat/reasoningControls";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import { useMachine } from "../machines/machine";
import { wslSystem } from "../right-sidebar/overview/overviewModel";
import { ContextMenu, type ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import { usePermissionMode } from "./usePermissionMode";
import styles from "./ComposerFooter.module.css";

interface ComposerFooterProps {
  sessionId: string;
  workspaceId: string;
  model: string | null;
  effort: string | null;
}

/** A value that opens its choices above it. */
function FooterMenu({ label, items, children }: { label: string; items: ContextMenuItem[]; children: ReactNode }) {
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  // The press that closes the menu must not open it again.
  const wasOpen = useRef(false);
  return (
    <>
      <button
        type="button"
        className={styles.engine}
        title={label}
        aria-haspopup="menu"
        aria-expanded={at !== null}
        onPointerDown={() => {
          wasOpen.current = at !== null;
        }}
        onClick={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          setAt(wasOpen.current ? null : { x: box.left, y: box.top - 6 });
          wasOpen.current = false;
        }}
      >
        {children}
        <Icon name="chevron-down" size={14} />
      </button>
      {at && (
        <ContextMenu x={at.x} y={at.y} above label={label} items={items} onClose={() => setAt(null)} />
      )}
    </>
  );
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

/** The machine that Claude works on, when it isn't simply this one. */
function Machine({ connectionId, path }: { connectionId: string | null; path?: string | null }) {
  const { label } = useMachine(connectionId ?? "");
  const wsl = connectionId ? null : wslSystem(path);
  const name = connectionId ? label : wsl;
  if (!name) return null;
  return (
    <span className={styles.part} title={name}>
      <Icon name={wsl ? "terminal" : "system"} size={14} />
      <span className={styles.name}>{name}</span>
    </span>
  );
}

/** Under the message box: where Claude works, and with what. */
export function ComposerFooter(props: ComposerFooterProps) {
  const { workspaceId } = props;
  const workspace = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const repoName = useAppStore(
    (s) => s.repositories.find((r) => r.id === workspace?.repository_id)?.name,
  );
  const path = workspace?.worktree_path;
  return (
    <div className={styles.footer}>
      <span className={styles.place}>
        {repoName && (
          <span className={styles.part} title={path ?? repoName}>
            <Icon name="folder" size={14} />
            <span className={styles.name}>{repoName}</span>
          </span>
        )}
        <Machine connectionId={workspace?.remote_connection_id ?? null} path={path} />
        {workspace?.branch_name && (
          <span className={styles.part} title={workspace.branch_name}>
            <Icon name="branch" size={14} />
            <span className={styles.name}>{workspace.branch_name}</span>
          </span>
        )}
      </span>
      <span className={styles.menus}>
        <Mode {...props} />
        <Engine {...props} />
      </span>
    </div>
  );
}
