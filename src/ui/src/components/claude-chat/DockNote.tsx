import type { Ref } from "react";
import { useTranslation } from "react-i18next";
import { Button, Icon, Surface } from "../ui";
import { LastLines } from "../claude-session/LastLines";
import styles from "./DockNote.module.css";

export interface DockAction {
  label: string;
  onClick: () => void;
  /** At most one of them. */
  primary?: boolean;
  ref?: Ref<HTMLButtonElement>;
}

interface DockNoteProps {
  title: string;
  detail?: string | null;
  /** What a program printed, below that. */
  lines?: string;
  /** Without one there is only something to know. */
  action?: string;
  onAction?: () => void;
  /** In place of `action`, where there is more to choose from. */
  actions?: DockAction[];
  onClose?: () => void;
}

/** News above the message box that needs one click. */
export function DockNote({ title, detail, lines, action, onAction, actions, onClose }: DockNoteProps) {
  const { t } = useTranslation("chat");
  return (
    <Surface className={styles.note} role="status">
      <div className={styles.text}>
        {title}
        {detail && <span className={styles.detail}>{detail}</span>}
        {lines && <LastLines text={lines} />}
      </div>
      {action && (
        <Button size="sm" variant="primary" onClick={onAction}>
          {action}
        </Button>
      )}
      {actions && <DockActions actions={actions} />}
      {onClose && (
        <Button
          className={styles.close}
          variant="ghost"
          size="sm"
          icon={<Icon name="close" size={14} />}
          aria-label={t("claude_notice_dismiss")}
          title={t("claude_notice_dismiss")}
          onClick={onClose}
        />
      )}
    </Surface>
  );
}

/** The buttons of a card: below its words where there is no room beside them. */
export function DockActions({ actions }: { actions: DockAction[] }) {
  return (
    <div className={styles.actions}>
      {actions.map(({ label, onClick, primary, ref }) => (
        <Button key={label} ref={ref} size="sm" variant={primary ? "primary" : "secondary"} onClick={onClick}>
          {label}
        </Button>
      ))}
    </div>
  );
}
