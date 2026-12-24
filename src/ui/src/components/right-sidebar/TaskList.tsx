import { memo, useRef, useState, type ReactNode, type RefObject } from "react";
import { sessionName } from "../sessions/sessionName";
import { Icon } from "../ui";
import { useTranslation } from "react-i18next";
import type {
  SubagentTaskRun,
  TaskRun,
  TrackedTask,
} from "../../hooks/useTaskTracker";
import type { WorkspaceTaskHistoryResult } from "../../hooks/useWorkspaceTaskHistory";
import { useActiveTaskScroll } from "../../hooks/useActiveTaskScroll";
import { SubagentDetails, SubagentStatus } from "./SubagentDetails";
import { SubagentPane } from "./SubagentPane";
import { ChildProcessList } from "./ChildProcessList";
import { ChildRunList } from "./ChildRunList";
import { useChildWorkCounts } from "../../hooks/useChildWorkCounts";
import { AgentStatus } from "../ui";
import { AgentProcessesSection } from "./AgentProcessesSection";
import { agentsTabStatusLine, type AgentProcessRow } from "./agentsPanelModel";
import { BoundedScrollPane } from "../shared/BoundedScrollPane";
import { TaskSign } from "../claude-chat/TaskSign";
import { cx } from "../ui/cx";
import { isAgentBusy } from "../../utils/agentStatus";
import { selectActiveSessionId, useAppStore, type AppState } from "../../stores/useAppStore";
import { fewAround } from "./overview/overviewModel";
import { useFew } from "./overview/OverviewParts";
import styles from "./TaskList.module.css";

/**
 * Pick the task the Tasks panel should keep in view — the agent's current
 * focus. Preference order:
 *   1. the task that is `in_progress`,
 *   2. otherwise the first `pending` task,
 *   3. otherwise the last task in the list, as a backstop.
 *
 * The backstop is intentionally status-agnostic: when nothing is actively
 * progressing (every task completed, or the list stalled entirely on
 * blocked work) the panel anchors on the end of the list rather than
 * scrolling nowhere.
 */
function findActiveTask(tasks: TrackedTask[]): TrackedTask | null {
  if (tasks.length === 0) return null;
  return (
    tasks.find((t) => t.status === "in_progress") ??
    tasks.find((t) => t.status === "pending") ??
    tasks[tasks.length - 1]
  );
}

function TaskItem({
  task,
  live,
  rowRef,
}: {
  task: TrackedTask;
  live: boolean;
  rowRef?: RefObject<HTMLDivElement | null>;
}) {
  const { t } = useTranslation();

  return (
    <div className={styles.task} ref={rowRef}>
      <TaskSign status={task.status} live={live} className={styles.sign} />
      <span
        className={cx(
          styles.description,
          task.status === "in_progress" && styles.now,
          task.status === "cancelled" && styles.cancelled,
        )}
      >
        {task.description || t("tasks_task_n", { id: task.id })}
      </span>
      {task.priority === "high" && (
        <span className={`${styles.priorityBadge} ${styles.priorityHigh}`}>
          !
        </span>
      )}
      {task.priority === "low" && (
        <span className={`${styles.priorityBadge} ${styles.priorityLow}`}>
          {t("tasks_priority_low")}
        </span>
      )}
    </div>
  );
}

function TaskRows({
  tasks,
  live = false,
  activeTask,
  activeRef,
}: {
  tasks: readonly TrackedTask[];
  /** Its agent is at work: the sign of the task in hand moves. */
  live?: boolean;
  /** When set, the matching row receives `activeRef` so the auto-scroll
   *  hook can find it. Only the Current section passes these. */
  activeTask?: TrackedTask | null;
  activeRef?: RefObject<HTMLDivElement | null>;
}) {
  return (
    <>
      {tasks.map((task) => (
        <TaskItem
          key={`${task.source}-${task.id}-${task.description}`}
          task={task}
          live={live}
          rowRef={activeRef && task === activeTask ? activeRef : undefined}
        />
      ))}
    </>
  );
}

/** Whether the agent of the session on screen works. */
function activeSessionWorks(s: AppState): boolean {
  const id = selectActiveSessionId(s);
  if (!id) return false;
  const claude = s.claudeSessions[id];
  if (claude) return claude.state === "running";
  const sessions = s.sessionsByWorkspace[s.selectedWorkspaceId ?? ""] ?? [];
  const status = sessions.find((session) => session.id === id)?.agent_status;
  return !!status && isAgentBusy(status);
}

function SubagentSection({ run }: { run: SubagentTaskRun }) {
  const { t } = useTranslation();
  return (
    <section
      className={styles.section}
      aria-label={t("tasks_subagent_aria", { label: run.label })}
    >
      <div className={styles.sectionHeader}>
        <span className={styles.subagentLabel} title={run.tooltip ?? run.label}>
          {run.label}
        </span>
        {run.agent && <SubagentStatus status={run.agent.status} />}
        {run.totalCount > 0 && <span className={styles.sectionMeta}>{run.completedCount}/{run.totalCount}</span>}
      </div>
      {run.agent && <SubagentDetails agent={run.agent} />}
      <TaskRows tasks={run.tasks} live />
    </section>
  );
}

function RunSummary({
  run,
  expanded,
  onToggle,
}: {
  run: TaskRun;
  expanded: boolean;
  onToggle: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={styles.run}>
      <button
        type="button"
        className={styles.runHeader}
        onClick={onToggle}
        aria-expanded={expanded}
      >
        <Icon name="chevron-right"
          size={14}
          className={`${styles.chevron} ${expanded ? styles.chevronOpen : ""}`}
          aria-hidden="true"
        />
        <span
          className={styles.runTitle}
          title={run.tooltip ?? run.label ?? undefined}
        >
          {run.label ?? t("tasks_run_n", { sequence: run.sequence })}
        </span>
        {run.agent && <SubagentStatus status={run.agent.status} />}
        {(!run.agent || run.totalCount > 0) && <span className={styles.runMeta}>{run.completedCount}/{run.totalCount}</span>}
      </button>
      {expanded && (
        <div className={styles.runTasks}>
          {run.agent && <SubagentDetails agent={run.agent} />}
          {run.explanation && (
            <div className={styles.explanation}>{run.explanation}</div>
          )}
          <TaskRows tasks={run.tasks} />
        </div>
      )}
    </div>
  );
}

const NO_PROCESSES: readonly AgentProcessRow[] = [];

/**
 * The Agents tab's scroll pane, in the design's order: the current
 * checklist; agents (launched agents, sub-agents, teammate lanes);
 * processes (the workspace's background processes, then the chat's live
 * process tree); history. Its empty line shows only when every one of
 * those is empty.
 */
export const TaskList = memo(function TaskList({
  taskHistory,
  workspaceId,
  backgroundProcesses = NO_PROCESSES,
  lead,
  afterTasks,
}: {
  taskHistory: WorkspaceTaskHistoryResult;
  /** Owner of `backgroundProcesses`; clicking one opens its terminal tab. */
  workspaceId?: string;
  backgroundProcesses?: readonly AgentProcessRow[];
  /** Sections above the checklist. With them there is no empty line. */
  lead?: ReactNode;
  /** Sections right below the checklist. */
  afterTasks?: ReactNode;
}) {
  const { t } = useTranslation(["common", "panel"]);
  const [expandedRuns, setExpandedRuns] = useState<Record<string, boolean>>({});
  const listRef = useRef<HTMLDivElement>(null);
  const live = useAppStore(activeSessionWorks);
  const { current, sessions, siblings, subagents } = taskHistory;
  const historyRuns = sessions.flatMap((entry) => entry.runs);

  // The active task drives auto-scroll: when its id changes the hook brings
  // the matching row into view (unless the user has scrolled away).
  const activeTask = findActiveTask(current.tasks);
  // With other sections around it the list shows where Claude is.
  const { shown: shownTasks, more: moreTasks } = useFew(
    current.tasks,
    lead
      ? fewAround(current.tasks, activeTask ? current.tasks.indexOf(activeTask) : 0)
      : current.tasks,
  );
  const { activeTaskRef, showPill, jumpToActive } = useActiveTaskScroll(
    listRef,
    activeTask?.id ?? null,
  );

  const hasCurrent = current.tasks.length > 0;
  const hasHistory = sessions.length > 0;
  const hasSiblings = siblings.length > 0;
  const processes = workspaceId ? backgroundProcesses : NO_PROCESSES;
  const childWork = useChildWorkCounts();
  const statusLine = agentsTabStatusLine(taskHistory, {
    backgroundProcesses: processes.length,
    ...childWork,
  });

  return (
    <div className={styles.container}>
      <BoundedScrollPane
        ref={listRef}
        className={lead ? `${styles.list} ${styles.overview}` : styles.list}
      >
        {lead}
        {!lead && statusLine && (
          <div className={styles.empty}>
            {statusLine === "loading" ? t("tasks_loading") : t("tasks_none")}
          </div>
        )}

        {hasCurrent && (
          <section className={styles.section} aria-label={t("tasks_current_aria")}>
            <div className={styles.sectionHeader}>
              <span>{lead ? t("panel:tasks") : t("tasks_current")}</span>
              <span className={styles.sectionMeta}>
                {current.completedCount}/{current.totalCount}
              </span>
            </div>
            {current.explanation && (
              <div className={styles.explanation}>{current.explanation}</div>
            )}
            <TaskRows
              tasks={shownTasks}
              live={live}
              activeTask={activeTask}
              activeRef={activeTaskRef}
            />
            {moreTasks && <ul className={styles.moreTasks}>{moreTasks}</ul>}
          </section>
        )}

        {afterTasks}

        <ChildRunList />
        <SubagentPane
          workspaceId={workspaceId}
          runs={subagents}
          historyRuns={historyRuns}
          renderRunTasks={(run) => <TaskRows tasks={run.tasks} live={live} />}
        />

        {hasSiblings &&
          siblings.map((sibling) => (
            <section
              key={`sibling-${sibling.session.id}`}
              className={styles.section}
              aria-label={t("tasks_sibling_aria", { name: sessionName(sibling.session, null, null) })}
            >
              <div className={styles.sectionHeader}>
                <span
                  className={styles.subagentLabel}
                  title={sessionName(sibling.session, null, null)}
                >
                  {sessionName(sibling.session, null, null)}
                  <AgentStatus state="running" decorative />
                </span>
                <span className={styles.sectionMeta}>
                  {sibling.current.completedCount}/{sibling.current.totalCount}
                </span>
              </div>
              {sibling.current.tasks.length > 0 && (
                <TaskRows tasks={sibling.current.tasks} live />
              )}
              {sibling.subagents.map((run) => (
                <SubagentSection key={run.id} run={run} />
              ))}
            </section>
          ))}

        {workspaceId && processes.length > 0 && (
          <AgentProcessesSection workspaceId={workspaceId} processes={processes} />
        )}
        <ChildProcessList />

        {hasHistory && (
          <section className={styles.section} aria-label={t("tasks_history_aria")}>
            <div className={styles.sectionHeader}>
              <span>{t("tasks_history")}</span>
              <span className={styles.sectionMeta}>
                {taskHistory.historyRunCount}
              </span>
            </div>
            {sessions.map(({ session, runs }) => (
              <div key={session.id} className={styles.sessionGroup}>
                <div className={styles.sessionHeader}>
                  <span className={styles.sessionName}>{sessionName(session, null, null)}</span>
                  {session.status === "Archived" && (
                    <span className={styles.archivedBadge}>{t("tasks_archived")}</span>
                  )}
                </div>
                {runs.map((run) => {
                  const key = `${session.id}:${run.id}`;
                  const expanded = expandedRuns[key] === true;
                  return (
                    <RunSummary
                      key={key}
                      run={run}
                      expanded={expanded}
                      onToggle={() =>
                        setExpandedRuns((prev) => ({
                          ...prev,
                          [key]: !(prev[key] === true),
                        }))
                      }
                    />
                  );
                })}
              </div>
            ))}
          </section>
        )}
      </BoundedScrollPane>

      {showPill && (
        <button
          type="button"
          className={styles.jumpToCurrent}
          onClick={jumpToActive}
          aria-label={t("tasks_jump_aria")}
        >
          <Icon name="chevron-down" size={14} aria-hidden="true" />
          <span>{t("tasks_jump")}</span>
        </button>
      )}
    </div>
  );
});
