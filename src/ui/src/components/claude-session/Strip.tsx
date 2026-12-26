import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button, Icon } from "../ui";
import { LastLines } from "./LastLines";
import styles from "./ClaudeSession.module.css";

interface StripProps {
  role: "alert" | "status" | "note";
  children: string;
  /** What a program printed, below the words. */
  lines?: string;
  action?: ReactNode;
  onDismiss?: () => void;
}

/** One line of news between the header and Claude's screen, or under it. */
export function Strip({ role, children, lines, action, onDismiss }: StripProps) {
  const { t } = useTranslation("chat");
  return (
    <div className={styles.strip} role={role} data-tone={role === "alert" ? "error" : undefined}>
      {lines ? (
        <div className={styles.stripLines}>
          {children}
          <LastLines text={lines} />
        </div>
      ) : (
        <span className={styles.stripText}>{children}</span>
      )}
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
