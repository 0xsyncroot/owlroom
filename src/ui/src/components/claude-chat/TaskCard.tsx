import { useId } from "react";
import { useTranslation } from "react-i18next";
import type { TrackedTask } from "../../hooks/useTaskTracker";
import { Icon } from "../ui";
import { useChatSurface } from "./chatSurface";
import { TaskSign } from "./TaskSign";
import { useOpened } from "./useOpened";
import styles from "./TaskCard.module.css";

/** A longer list is one line until somebody opens it. */
const SHOWN_WHOLE = 6;

/** Claude's own list of tasks, with where it is. */
export function TaskCard({ id, tasks, live }: { id: string; tasks: TrackedTask[]; live: boolean }) {
  const { t } = useTranslation("chat");
  const { hold } = useChatSurface();
  const [opened, setOpened] = useOpened(`tasks:${id}`);
  const listId = useId();
  const folds = tasks.length > SHOWN_WHOLE;
  const open = !folds || opened;
  const done = tasks.filter((task) => task.status === "completed").length;
  const current = open ? undefined : tasks.find((task) => task.status === "in_progress");
  const head = (
    <>
      <span className={styles.name}>{t("claude_chat_tasks")}</span>
      <span className={styles.count}>
        {t("agent_question_progress", { current: done, total: tasks.length })}
      </span>
      {current && <span className={styles.current}>{current.description}</span>}
    </>
  );
  return (
    <section className={styles.card} aria-label={t("claude_chat_tasks")} data-open={open || undefined}>
      <h3 className={styles.title}>
        {folds ? (
          <button
            type="button"
            className={styles.fold}
            aria-expanded={open}
            aria-controls={open ? listId : undefined}
            onClick={(e) => {
              // At the end of the conversation it opens upwards.
              if (!live) hold(e.currentTarget);
              setOpened(!opened);
            }}
          >
            {head}
            <Icon name="chevron-right" size={14} className={styles.chevron} />
          </button>
        ) : (
          head
        )}
      </h3>
      {open && (
        <ul id={listId} className={styles.list}>
          {tasks.map((task) => (
            <li key={task.id} className={styles.task} data-status={task.status}>
              <TaskSign status={task.status} live={live} className={styles.glyph} />
              <span>{task.description}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
