import { Button, Surface } from "../ui";
import styles from "./DockNote.module.css";

interface DockNoteProps {
  title: string;
  detail?: string | null;
  /** Without one there is only something to know. */
  action?: string;
  onAction?: () => void;
}

/** News above the message box that needs one click. */
export function DockNote({ title, detail, action, onAction }: DockNoteProps) {
  return (
    <Surface className={styles.note} role="status">
      <div className={styles.text}>
        {title}
        {detail && <span className={styles.detail}>{detail}</span>}
      </div>
      {action && (
        <Button size="sm" variant="primary" onClick={onAction}>
          {action}
        </Button>
      )}
    </Surface>
  );
}
