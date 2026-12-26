import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { TrackedTask } from "../../hooks/useTaskTracker";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { anyPersonLabel } from "../claude-session/people";
import { peopleOf, waitingKey } from "../human-team/waitingFor";
import { nowOf } from "./now";
import { TaskCard } from "./TaskCard";
import type { Turn } from "./turns";
import { NowLine } from "./Work";

interface TaskList {
  id: string;
  tasks: TrackedTask[];
}

/** The end of the conversation: Claude's tasks and what it does right now, or
 *  whose answer it waits for. */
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
  const waitsFor = useAppStore((s) => waitingKey(s, [sessionId]));
  if (working) return <AtWork sessionId={sessionId} turn={turn} tasks={tasks} writing={writing} />;
  return waitsFor ? <Waits sessionId={sessionId} people={waitsFor} /> : null;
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

function Waits({ sessionId, people }: { sessionId: string; people: string }) {
  const { t } = useTranslation(["panel", "chat"]);
  const { t: tChat } = useTranslation("chat");
  const since = useAppStore((s) => selectClaudeSession(sessionId)(s)?.state_since_ms ?? null);
  const names = peopleOf(people).map((person) => anyPersonLabel(tChat, person));
  return <NowLine waits={t("panel:waiting_for", { people: names.join(", ") })} since={since} />;
}
