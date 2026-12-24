import { useMemo } from "react";
import { useShallow } from "zustand/react/shallow";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { selectActiveSessionId, useAppStore } from "../../stores/useAppStore";
import type { useWorkspaceTaskHistory } from "../../hooks/useWorkspaceTaskHistory";
import { HumanTeam } from "../human-team/HumanTeam";
import { BackgroundTasks } from "./overview/BackgroundTasks";
import { EnvironmentSection } from "./overview/EnvironmentSection";
import { FilesSection } from "./overview/FilesSection";
import { checklistOf, taskCalls } from "./overview/overviewModel";
import { useClaudeOverview } from "./overview/useClaudeOverview";
import { TaskList } from "./TaskList";
import { deriveAgentProcesses } from "./agentsPanelModel";
import styles from "./AgentsPanel.module.css";

interface AgentsPanelProps {
  workspaceId: string;
  taskHistory: ReturnType<typeof useWorkspaceTaskHistory>;
}

/**
 * The right panel's Overview (stored id `tasks`): where the session works,
 * the people, the current checklist, what runs in the background and the
 * files Claude wrote. Below them what other agents have to show: launched
 * agents, sub-agents and teammate lanes, processes, history. TaskList lays
 * it out.
 */
export function AgentsPanel({ workspaceId, taskHistory }: AgentsPanelProps) {
  // The whole map changes only when a background task is added, updated or
  // removed, not on streamed messages; derive this workspace's rows here.
  const bySession = useAppStore((s) => s.agentBackgroundTasksBySessionId);
  const processes = useMemo(
    () => deriveAgentProcesses(bySession, workspaceId),
    [bySession, workspaceId],
  );
  const workspace = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const sessionId = useAppStore(selectActiveSessionId);
  const claudeId = useAppStore((s) => selectClaudeSession(sessionId)(s)?.chat_session_id ?? null);
  const overview = useClaudeOverview(claudeId);
  const showsTeam = useAppStore((s) => s.localServerRunning || !!workspace?.remote_connection_id);
  const history = useWithClaudesTasks(taskHistory, claudeId);

  return (
    <div className={styles.panel}>
      <TaskList
        taskHistory={history}
        workspaceId={workspaceId}
        backgroundProcesses={processes}
        lead={
          workspace && (
            <>
              <EnvironmentSection workspace={workspace} sessionId={sessionId} />
              {showsTeam && <HumanTeam connectionId={workspace.remote_connection_id} />}
            </>
          )
        }
        afterTasks={
          workspace &&
          claudeId &&
          overview && (
            <>
              <BackgroundTasks
                // Another session starts folded.
                key={`tasks:${claudeId}`}
                workspaceId={workspaceId}
                sessionId={claudeId}
                overview={overview}
              />
              <FilesSection
                key={`files:${claudeId}`}
                workspace={workspace}
                files={overview.files}
              />
            </>
          )
        }
      />
    </div>
  );
}

/** Claude in its terminal keeps the checklist in the conversation. */
function useWithClaudesTasks(
  history: AgentsPanelProps["taskHistory"],
  claudeId: string | null,
): AgentsPanelProps["taskHistory"] {
  const calls = useAppStore(
    useShallow((s) => taskCalls(claudeId ? s.claudeChats[claudeId]?.entries : undefined)),
  );
  return useMemo(() => {
    const tasks = checklistOf(calls);
    if (tasks.length === 0 || history.current.tasks.length > 0) return history;
    const completedCount = tasks.filter((task) => task.status === "completed").length;
    return { ...history, current: { tasks, completedCount, totalCount: tasks.length } };
  }, [calls, history]);
}
