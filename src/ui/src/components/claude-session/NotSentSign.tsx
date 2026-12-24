import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { Icon } from "../ui";
import styles from "./ClaudeSession.module.css";

/** On a row: a message failed after the person had left the session. */
export function NotSentSign({ sessionId }: { sessionId: string }) {
  const { t } = useTranslation("chat");
  const notSent = useAppStore((s) => s.claudeNotSent[sessionId] === true);
  if (!notSent) return null;
  const label = t("claude_row_not_sent");
  return (
    <span className={styles.notSent} title={label}>
      <Icon name="warning" size={14} label={label} />
    </span>
  );
}
