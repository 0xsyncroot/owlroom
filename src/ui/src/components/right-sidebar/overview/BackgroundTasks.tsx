import { memo, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNow } from "../../../hooks/useNow";
import type { ClaudeOverview, ClaudeTask } from "../../../types/claudeOverview";
import { showClaudePlace } from "../../activity/useClaudePlace";
import { formatDurationMs } from "../../chat/chatHelpers";
import { Icon, WorkingSign, type IconName } from "../../ui";
import { useSessionAgent } from "../../claude-session/sessionAgent";
import { splitTasks } from "./overviewModel";
import { OverviewRow, OverviewSection, useFew } from "./OverviewParts";
import { useClaudeCommand } from "./useClaudeCommand";
import styles from "./Overview.module.css";

const GLYPHS: Record<Exclude<ClaudeTask["status"], "running">, IconName> = {
  completed: "task-done",
  failed: "warning",
  stopped: "ci-skipped",
};

/** The dots that turn are those of the chat's "2 subagents working". */
function StatusSign({ status }: { status: ClaudeTask["status"] }) {
  const { t } = useTranslation("panel");
  const label = t(`task_${status}`);
  if (status !== "running") {
    return (
      <Icon
        name={GLYPHS[status]}
        size={14}
        label={label}
        className={status === "failed" ? styles.failed : undefined}
      />
    );
  }
  return (
    <span role="img" aria-label={label} className={styles.sign}>
      <WorkingSign />
    </span>
  );
}

interface BackgroundTasksProps {
  workspaceId: string;
  sessionId: string;
  overview: ClaudeOverview;
}

/** The agents and commands that Claude started and doesn't wait for. */
export function BackgroundTasks({ workspaceId, sessionId, overview }: BackgroundTasksProps) {
  const { t } = useTranslation("panel");
  const { running, finished } = useMemo(() => splitTasks(overview.tasks), [overview.tasks]);
  const { shown, more } = useFew(running);
  const [open, setOpen] = useState(false);
  const over = overview.finished;
  if (running.length === 0 && over === 0) return null;
  const row = (task: ClaudeTask) => (
    <TaskRow
      key={task.id}
      title={task.title}
      status={task.status}
      startedMs={task.started_ms}
      endedMs={task.ended_ms}
      entryId={task.entry_id}
      workspaceId={workspaceId}
      sessionId={sessionId}
    />
  );
  return (
    <OverviewSection title={t("background_tasks")}>
      {shown.map(row)}
      {more}
      {over > 0 && (
        <OverviewRow
          icon={<Icon name={open ? "chevron-down" : "chevron-right"} size={14} />}
          expanded={open}
          onClick={() => setOpen(!open)}
          value={
            overview.failed > 0 && (
              <span className={styles.failed}>{t("tasks_failed", { count: overview.failed })}</span>
            )
          }
        >
          <span className={styles.dim}>{t("tasks_finished", { count: over })}</span>
        </OverviewRow>
      )}
      {open && finished.map(row)}
      {open && over > finished.length && (
        <li className={styles.note}>{t("tasks_last", { count: finished.length })}</li>
      )}
    </OverviewSection>
  );
}

const TaskRow = memo(function TaskRow({
  title,
  status,
  startedMs,
  endedMs,
  entryId,
  workspaceId,
  sessionId,
}: {
  title: string;
  status: ClaudeTask["status"];
  startedMs: number;
  endedMs: number | null;
  entryId: string | null;
  workspaceId: string;
  sessionId: string;
}) {
  const { t } = useTranslation("panel");
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const isClaude = useSessionAgent(sessionId) === "claude";
  const runs = status === "running";
  return (
    <OverviewRow
      icon={<StatusSign status={status} />}
      title={title}
      onClick={entryId ? () => showClaudePlace(workspaceId, sessionId, entryId) : undefined}
      value={
        runs ? (
          <RunningTime sinceMs={startedMs} />
        ) : (
          <>
            {status !== "completed" && (
              <span className={status === "failed" ? styles.failed : undefined}>
                {t(`task_${status}`)}
              </span>
            )}
            {endedMs !== null && (
              <span className={styles.number}>{formatDurationMs(endedMs - startedMs)}</span>
            )}
          </>
        )
      }
      action={
        runs && isClaude
          ? {
              icon: "terminal",
              label: t("manage_in_claude"),
              off,
              onClick: () => run("/tasks"),
            }
          : undefined
      }
    >
      <span className={styles.main}>{title}</span>
    </OverviewRow>
  );
});

function RunningTime({ sinceMs }: { sinceMs: number }) {
  const now = useNow(true);
  return <span className={styles.number}>{formatDurationMs(now - sinceMs)}</span>;
}
