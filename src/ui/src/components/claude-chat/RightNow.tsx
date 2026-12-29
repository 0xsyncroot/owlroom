import { useMemo } from "react";
import type { TrackedTask } from "../../hooks/useTaskTracker";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { nowOf } from "./now";
import { TaskCard } from "./TaskCard";
import type { Turn } from "./turns";
import { NowLine } from "./Work";

interface TaskList {
  id: string;
  tasks: TrackedTask[];
}

/** The end of the conversation: Claude's tasks and what it does right now. */
export function RightNow({
  sessionId,
  turn,
  tasks,
  working,
  writing,
}: {
  sessionId: string;
  /** The last one. */
  turn: Turn | undefined;
  /** What Claude has on its list, null without one. */
  tasks: TaskList | null;
  working: boolean;
  /** Its words are coming in above. */
  writing: boolean;
}) {
  return working ? <AtWork sessionId={sessionId} turn={turn} tasks={tasks} writing={writing} /> : null;
}

function AtWork({
  sessionId,
  turn,
  tasks,
  writing,
}: {
  sessionId: string;
  turn: Turn | undefined;
  tasks: TaskList | null;
  writing: boolean;
}) {
  const retry = useAppStore((s) => selectClaudeSession(sessionId)(s)?.retry);
  const now = useMemo(() => nowOf(turn, writing), [turn, writing]);
  return (
    <>
      {tasks && <TaskCard id={tasks.id} tasks={tasks.tasks} live />}
      <NowLine now={now} retry={retry} />
    </>
  );
}
