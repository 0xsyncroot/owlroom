import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { interruptPtyForeground } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import { Icon } from "../ui";
import styles from "./Sidebar.module.css";

function truncateCommand(cmd: string, maxLen: number): string {
  if (cmd.length <= maxLen) return cmd;
  return cmd.slice(0, maxLen - 3) + "...";
}

/** The commands that run in the terminals of a session's folder: how many,
 *  and on a click which, each with a button that stops it. */
export function RunningCommands({ workspaceId }: { workspaceId: string }) {
  const { t } = useTranslation("sidebar");
  const [expanded, setExpanded] = useState(false);
  const listId = useId();
  const commands = useAppStore((s) =>
    s.showSidebarRunningCommands ? s.workspaceTerminalCommands[workspaceId] : undefined,
  );
  const entries = commands ? Object.entries(commands) : [];
  if (entries.length === 0) return null;
  return (
    <>
      <button
        type="button"
        className={styles.terminalCommandSummary}
        onClick={(e) => {
          e.stopPropagation();
          setExpanded(!expanded);
        }}
        title={expanded ? t("command_collapse") : t("command_expand")}
        aria-expanded={expanded}
        aria-controls={listId}
      >
        <span className={styles.iconWrap} aria-label={t("command_running")}>
          <Icon name="terminal" size={12} className={styles.runningIcon} />
        </span>
        <span className={styles.commandText}>
          {t("command_count_running", { count: entries.length })}
        </span>
        <Icon
          name={expanded ? "chevron-down" : "chevron-right"}
          size={12}
          className={styles.commandChevron}
        />
      </button>
      {expanded && (
        <div id={listId} role="group" aria-label={t("command_running_commands")}>
          {entries.map(([ptyId, command]) => (
            <div key={ptyId} className={styles.terminalCommandItem}>
              <span className={styles.commandText} title={command ?? ""}>
                {truncateCommand(command ?? t("command_running_placeholder"), 40)}
              </span>
              <button
                type="button"
                className={styles.commandStopBtn}
                onClick={(e) => {
                  e.stopPropagation();
                  void interruptPtyForeground(Number(ptyId)).catch((err) =>
                    console.error("[Sidebar] Failed to interrupt PTY command:", err),
                  );
                }}
                title={t("command_stop")}
                aria-label={t("command_stop")}
              >
                <Icon name="close" size={12} />
              </button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
