import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import { useAppStore } from "../../stores/useAppStore";
import { useWhyNotInClaude } from "../claude-session/runInClaude";
import { useSessionAgent } from "../claude-session/sessionAgent";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import { openSessionTool, type SessionTool } from "../session-tools/sessionTools";
import { ContextMenu, type ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import { usePermissionMode } from "./usePermissionMode";
import styles from "./ClaudeComposer.module.css";

interface PlusMenuProps {
  sessionId: string;
  workspaceId: string;
  isRemote: boolean;
  onPickFiles: () => void;
  /** Null while the message box can't take a "/". */
  onSlash: (() => void) | null;
}

/** "+" beside the message box: what can go with a message, and what Claude
 *  Code has for the session. */
export function PlusMenu({ sessionId, workspaceId, isRemote, onPickFiles, onSlash }: PlusMenuProps) {
  const { t } = useTranslation(["chat", "panel"]);
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const isThere = useWhyNotInClaude(sessionId) !== "not-running";
  const mode = usePermissionMode(sessionId, off);
  const holder = useSessionAgent(sessionId);
  // The rest is Claude Code's own.
  const isClaude = holder === "claude";
  // Without a dialog of the system files still come by drop and paste.
  const canBrowse = useAppStore((s) => s.fileDialogAvailable !== false);

  const command = (label: string, icon: "connector" | "plugin", line: string): ContextMenuItem => ({
    label,
    icon: <Icon name={icon} />,
    disabled: off !== null,
    disabledReason: off ?? undefined,
    onSelect: () => run(line),
  });
  const addFolder = async () => {
    const folder = await open({ directory: true, multiple: false });
    if (typeof folder === "string") run(`/add-dir ${folder}`);
  };
  const tool = (label: string, which: SessionTool, icon: "connector" | "skill"): ContextMenuItem => ({
    label,
    icon: <Icon name={icon} />,
    disabled: !isThere,
    disabledReason: t("panel:tools_off"),
    onSelect: () => openSessionTool(which, { sessionId, workspaceId }),
  });
  const items: ContextMenuItem[] = [
    ...(canBrowse
      ? [
          {
            label: t("plus_files"),
            icon: <Icon name="attach" />,
            shortcut: isMacHotkeyPlatform() ? "⌘U" : "Ctrl+U",
            onSelect: onPickFiles,
          },
        ]
      : []),
    ...(canBrowse && !isRemote && isClaude
      ? [
          {
            label: t("plus_folder"),
            icon: <Icon name="folder" />,
            disabled: off !== null,
            disabledReason: off ?? undefined,
            onSelect: addFolder,
          },
        ]
      : []),
    ...(isClaude
      ? [
          {
            label: t("plus_commands"),
            icon: <Icon name="slash-command" />,
            disabled: !onSlash,
            disabledReason: t("plus_commands_off"),
            onSelect: () => onSlash?.(),
          },
          ...(isRemote ? [command(t("panel:connectors"), "connector", "/mcp")] : []),
        ]
      : []),
    ...(isRemote
      ? []
      : [
          tool(t("panel:connectors"), "mcp", "connector"),
          // Antigravity doesn't say which ones it has.
          ...(holder === "antigravity" ? [] : [tool(t("panel:skills"), "skills", "skill")]),
        ]),
    ...(isClaude
      ? [command(t("plus_plugins"), "plugin", "/plugin"), ...(mode ? [mode] : [])]
      : []),
  ];

  // The press that closes the menu must not open it again.
  const wasOpen = useRef(false);
  if (items.length === 0) return null;
  return (
    <div className={styles.attach}>
      <button
        type="button"
        className={styles.tool}
        aria-label={t("plus_open")}
        title={t("plus_open")}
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
        <Icon name="add" />
      </button>
      {at && (
        <ContextMenu
          x={at.x}
          y={at.y}
          above
          label={t("plus_open")}
          items={items}
          onClose={() => setAt(null)}
        />
      )}
    </div>
  );
}
