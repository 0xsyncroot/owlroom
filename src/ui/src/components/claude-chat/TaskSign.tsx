import { useTranslation } from "react-i18next";
import type { TaskStatus } from "../../hooks/useTaskTracker";
import { Icon, WorkingSign, type IconName } from "../ui";
import { cx } from "../ui/cx";
import styles from "./TaskSign.module.css";

const GLYPH: Record<TaskStatus, IconName> = {
  pending: "task-open",
  in_progress: "task-open",
  completed: "task-done",
  blocked: "warning",
  cancelled: "ci-skipped",
};

/** Where one of Claude's tasks is, the same in every list. Its dots turn only
 *  while Claude is `live` at work: nothing runs any more once a turn is over. */
export function TaskSign({
  status,
  live,
  className,
}: {
  status: TaskStatus;
  live: boolean;
  className?: string;
}) {
  const { t } = useTranslation("chat");
  return (
    <span
      className={cx(styles.sign, className)}
      role="img"
      aria-label={t(`claude_chat_task_${status}`)}
    >
      {live && status === "in_progress" ? <WorkingSign /> : <Icon name={GLYPH[status]} />}
    </span>
  );
}
