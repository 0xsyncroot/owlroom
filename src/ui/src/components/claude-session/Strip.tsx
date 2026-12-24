import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button, Icon } from "../ui";
import styles from "./ClaudeSession.module.css";

interface StripProps {
  role: "alert" | "status" | "note";
  children: string;
  action?: ReactNode;
  onDismiss?: () => void;
}

/** One line of news between the header and Claude's screen, or under it. */
export function Strip({ role, children, action, onDismiss }: StripProps) {
  const { t } = useTranslation("chat");
  return (
    <div className={styles.strip} role={role} data-tone={role === "alert" ? "error" : undefined}>
      <span className={styles.stripText}>{children}</span>
      {action}
      {onDismiss && (
        <Button
          variant="ghost"
          size="sm"
          icon={<Icon name="close" size={14} />}
          aria-label={t("claude_notice_dismiss")}
          title={t("claude_notice_dismiss")}
          onClick={onDismiss}
        />
      )}
    </div>
  );
}
