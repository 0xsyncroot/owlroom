import { useTranslation } from "react-i18next";
import { showOverview } from "../right-sidebar/overview/showOverview";
import { useClaudeOverview } from "../right-sidebar/overview/useClaudeOverview";
import { WorkingSign } from "../ui";
import styles from "./BackgroundLine.module.css";

/** What still runs while Claude itself waits. */
export function BackgroundLine({ sessionId, workspaceId }: { sessionId: string; workspaceId: string }) {
  const { t } = useTranslation("chat");
  const running = (useClaudeOverview(sessionId)?.tasks ?? []).filter((task) => task.status === "running");
  if (running.length === 0) return null;
  const agents = running.filter((task) => task.kind === "agent").length;
  const commands = running.length - agents;
  const words = [
    ...(agents > 0 ? [t("claude_bg_agents", { count: agents })] : []),
    ...(commands > 0 ? [t("claude_bg_commands", { count: commands })] : []),
  ];
  return (
    <button type="button" className={styles.line} onClick={() => showOverview(workspaceId)}>
      <WorkingSign />
      <span>{words.join(t("claude_chat_list_comma"))}</span>
    </button>
  );
}
