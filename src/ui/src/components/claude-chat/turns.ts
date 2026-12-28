import { processActivities, type TrackedTask } from "../../hooks/useTaskTracker";
import type { ToolActivity } from "../../stores/slices/chatSlice";
import { parseToolInput } from "../../utils/toolInput";
import type {
  ClaudeChatEntry,
  ClaudeDeliveryEntry,
  ClaudeIdleEntry,
  ClaudeNoteEntry,
  ClaudePeerEntry,
  ClaudePromptEntry,
  ClaudeTaskEntry,
  ClaudeTextEntry,
  ClaudeThinkingEntry,
  ClaudeToolEntry,
} from "../../types/claudeChat";

/** What Claude did, and what came in meanwhile from other sessions and from
 *  the background. */
export type WorkEntry = ClaudeToolEntry | ClaudeThinkingEntry | ClaudePeerEntry | ClaudeTaskEntry;

export interface AnsweredQuestion {
  question: string;
  answer: string;
}

export type TurnBlock =
  | { type: "text"; id: string; entry: ClaudeTextEntry }
  /** What Claude did between two texts: one line that opens. */
  | { type: "work"; id: string; entries: WorkEntry[] }
  | { type: "tasks"; id: string; tasks: TrackedTask[] }
  /** What a person answered to Claude's questions. */
  | { type: "answers"; id: string; answers: AnsweredQuestion[] }
  | { type: "note"; id: string; entry: ClaudeNoteEntry }
  | { type: "delivery"; id: string; entry: ClaudeDeliveryEntry }
  | { type: "idle"; id: string; entry: ClaudeIdleEntry };

/** What a person or another session sent and everything Claude did about it. */
export interface Turn {
  id: string;
  prompt: ClaudePromptEntry | null;
  blocks: TurnBlock[];
  /** How long it took, once it is over. */
  durationMs: number | null;
  entries: ClaudeChatEntry[];
}

/** Like a prompt they give Claude something to do. */
const FROM_OUTSIDE = new Set<ClaudeChatEntry["kind"]>(["peer", "task"]);

/** Another agent goes on from there. */
const goesOn = (entry: ClaudeChatEntry) => entry.kind === "note" && entry.note === "agent";

/** Whether `next` says how the message ended that was held. */
const isOverWith = (held: ClaudeDeliveryEntry, next: ClaudeDeliveryEntry) =>
  held.state === "held" &&
  next.state !== "held" &&
  next.state !== "asks" &&
  held.session !== "" &&
  held.session === next.session;

/** Several from outside in a row are taken up together. */
function beginsTurn(entry: ClaudeChatEntry, before: ClaudeChatEntry): boolean {
  if (entry.kind === "prompt") return true;
  // Below the end of what the last agent did, not in it.
  if (goesOn(entry)) return !goesOn(before);
  return FROM_OUTSIDE.has(entry.kind) && !FROM_OUTSIDE.has(before.kind);
}

const TASK_TOOLS = new Set(["TodoWrite", "TaskCreate", "TaskUpdate", "TaskStop"]);
/** They only look something up in the list that shows anyway. */
const QUIET_TOOLS = new Set(["TaskList", "TaskGet"]);

export function asActivity(entry: ClaudeToolEntry): ToolActivity {
  return {
    toolUseId: entry.id,
    toolName: entry.name,
    inputJson: entry.input,
    resultText: entry.result ?? "",
    collapsed: true,
    summary: entry.title,
  };
}

/** Claude keeps the answers only as a sentence:
 *  `…: "Which one?"="The first", "And then?"="…". …` */
export function answeredQuestions(entry: ClaudeToolEntry): AnsweredQuestion[] {
  if (entry.name !== "AskUserQuestion" || entry.status !== "done" || !entry.result) return [];
  const questions = parseToolInput(entry.input)?.questions;
  if (!Array.isArray(questions)) return [];
  const { result } = entry;
  const texts = questions.map((q: { question?: unknown }) => q?.question);
  const found: AnsweredQuestion[] = [];
  for (const [i, question] of texts.entries()) {
    if (typeof question !== "string") return [];
    const start = result.indexOf(`"${question}"="`);
    if (start < 0) return [];
    const rest = result.slice(start + question.length + 4);
    const next = i + 1 < texts.length ? rest.indexOf(`", "${texts[i + 1]}"="`) : -1;
    const end = next >= 0 ? next : rest.search(/"(?=[,.]|$)/);
    if (end < 0) return [];
    found.push({ question, answer: rest.slice(0, end) });
  }
  return found;
}

/** Claude's list of tasks through the conversation. */
class TaskList {
  private created = new Map<string, TrackedTask>();
  private todos = new Map<string, TrackedTask>();
  private nextId = { value: 1 };

  copy(): TaskList {
    const own = (tasks: Map<string, TrackedTask>) =>
      new Map(Array.from(tasks, ([id, task]) => [id, { ...task }]));
    const list = new TaskList();
    list.created = own(this.created);
    list.todos = own(this.todos);
    list.nextId = { ...this.nextId };
    return list;
  }

  /** Take one call and give the list as it is then. */
  take(entry: ClaudeToolEntry): TrackedTask[] {
    // A finished list is over: the next task starts another.
    if (entry.name === "TaskCreate" && isOver(this.created.values())) this.created.clear();
    processActivities([asActivity(entry)], this.created, this.todos, this.nextId);
    const shown = entry.name === "TodoWrite" ? this.todos : this.created;
    return [...shown.values()].map((task) => ({ ...task }));
  }
}

export function isOver(tasks: Iterable<TrackedTask>): boolean {
  const all = [...tasks];
  return all.length > 0 && all.every((t) => t.status === "completed" || t.status === "cancelled");
}

function buildTurn(entries: ClaudeChatEntry[], tasks: TaskList): Turn {
  const [first] = entries;
  const turn: Turn = {
    id: first.id,
    prompt: first.kind === "prompt" ? first : null,
    blocks: [],
    durationMs: null,
    entries,
  };
  let work: WorkEntry[] | null = null;
  let list: Extract<TurnBlock, { type: "tasks" }> | null = null;
  const addWork = (entry: WorkEntry) => {
    if (!work) {
      work = [];
      turn.blocks.push({ type: "work", id: entry.id, entries: work });
    }
    work.push(entry);
  };

  for (const entry of entries) {
    if (entry.kind === "thinking" || entry.kind === "peer" || entry.kind === "task") {
      addWork(entry);
    } else if (entry.kind === "text") {
      if (!entry.text.trim()) continue;
      work = null;
      turn.blocks.push({ type: "text", id: entry.id, entry });
    } else if (entry.kind === "note") {
      if (entry.note === "turn_end") {
        if (entry.duration_ms) turn.durationMs = (turn.durationMs ?? 0) + entry.duration_ms;
        continue;
      }
      work = null;
      // Switched again before anybody wrote: only the last one counts.
      const last = turn.blocks.at(-1);
      if (goesOn(entry) && last?.type === "note" && goesOn(last.entry)) turn.blocks.pop();
      turn.blocks.push({ type: "note", id: entry.id, entry });
    } else if (entry.kind === "delivery") {
      work = null;
      // Only how it ended counts.
      const held = turn.blocks.findIndex((block) => block.type === "delivery" && isOverWith(block.entry, entry));
      if (held >= 0) turn.blocks.splice(held, 1);
      turn.blocks.push({ type: "delivery", id: entry.id, entry });
    } else if (entry.kind === "idle") {
      work = null;
      turn.blocks.push({ type: "idle", id: entry.id, entry });
    } else if (entry.kind === "tool") {
      if (QUIET_TOOLS.has(entry.name)) continue;
      const answers = answeredQuestions(entry);
      if (answers.length > 0) {
        work = null;
        turn.blocks.push({ type: "answers", id: entry.id, answers });
        continue;
      }
      if (!TASK_TOOLS.has(entry.name)) {
        addWork(entry);
        continue;
      }
      const now = tasks.take(entry);
      if (list) {
        list.tasks = now;
      } else if (now.length > 0) {
        // One card for each turn, that changes in place.
        list = { type: "tasks", id: entry.id, tasks: now };
        turn.blocks.push(list);
        work = null;
      }
    }
  }
  return turn;
}

function tasksOf(turn: Turn): TrackedTask[] {
  for (const block of turn.blocks) if (block.type === "tasks") return block.tasks;
  return [];
}

const sameItems = <T>(a: readonly T[], b: readonly T[]) =>
  a.length === b.length && a.every((item, i) => item === b[i]);
const sameTasks = (a: TrackedTask[], b: TrackedTask[]) =>
  a.length === b.length &&
  a.every((t, i) => t.status === b[i].status && t.description === b[i].description);

function sameTurn(a: Turn, b: Turn): boolean {
  return sameItems(a.entries, b.entries) && sameTasks(tasksOf(a), tasksOf(b));
}

function sameBlock(a: TurnBlock, b: TurnBlock): boolean {
  switch (b.type) {
    case "work":
      return a.type === "work" && sameItems(a.entries, b.entries);
    case "tasks":
      return a.type === "tasks" && sameTasks(a.tasks, b.tasks);
    case "answers":
      return (
        a.type === "answers" &&
        a.answers.length === b.answers.length &&
        a.answers.every(({ answer }, i) => answer === b.answers[i].answer)
      );
    default:
      return a.type === b.type && a.entry === b.entry;
  }
}

/** `turn`, with the parts of `old` that are still the same. */
function withOldBlocks(turn: Turn, old: Turn): Turn {
  const known = new Map(old.blocks.map((block) => [block.id, block]));
  const blocks = turn.blocks.map((block) => {
    const before = known.get(block.id);
    return before && sameBlock(before, block) ? before : block;
  });
  return { ...turn, blocks };
}

interface Grouped {
  entries: ClaudeChatEntry[];
  turns: Turn[];
  /** Claude's list of tasks as it was before each turn. */
  tasks: TaskList[];
}

/** Changes are nearly always at the end: how many turns are before them. */
function untouchedTurns({ entries: old, turns }: Grouped, entries: ClaudeChatEntry[]): number {
  let same = 0;
  while (same < old.length && old[same] === entries[same]) same += 1;
  let count = 0;
  let end = 0;
  for (const turn of turns) {
    end += turn.entries.length;
    // Its last entry and the first one after it.
    if (end >= same) break;
    count += 1;
  }
  return count;
}

function group(entries: ClaudeChatEntry[], before: Grouped): Grouped {
  const untouched = untouchedTurns(before, entries);
  const known = new Map(before.turns.map((turn) => [turn.id, turn]));
  const turns = before.turns.slice(0, untouched);
  const lists = before.tasks.slice(0, untouched);
  let from = turns.reduce((sum, turn) => sum + turn.entries.length, 0);
  const tasks = before.tasks[untouched]?.copy() ?? new TaskList();
  for (let i = from + 1; i <= entries.length; i++) {
    if (i < entries.length && !beginsTurn(entries[i], entries[i - 1])) continue;
    lists.push(tasks.copy());
    const turn = buildTurn(entries.slice(from, i), tasks);
    from = i;
    const old = known.get(turn.id);
    turns.push(!old ? turn : sameTurn(old, turn) ? old : withOldBlocks(turn, old));
  }
  return { entries, turns, tasks: lists };
}

/** Put the entries together to turns. A turn that didn't change is the same
 *  object as before, so that its part of the screen is not drawn again; in one
 *  that did, the same goes for its blocks. */
export function groupTurns(entries: ClaudeChatEntry[], before: Turn[] = []): Turn[] {
  return group(entries, { entries: [], turns: before, tasks: [] }).turns;
}

/** Groups the entries of one conversation, again and again. */
export function turnGrouper(): (entries: ClaudeChatEntry[]) => Turn[] {
  let before: Grouped = { entries: [], turns: [], tasks: [] };
  return (entries) => (before = group(entries, before)).turns;
}

/** Who did each turn: the last note says who went on from there. Before the
 *  first one it was Claude, and without any the one that holds the session.
 *  Null where only an older entry, that is not loaded, could tell. */
export function agentsOfTurns(
  turns: readonly Turn[],
  holder: string,
  hasMore = false,
): (string | null)[] {
  const next = turns.map(({ blocks }) => {
    const note = blocks.findLast((block) => block.type === "note" && goesOn(block.entry));
    return note?.type === "note" ? note.entry.text : null;
  });
  const switched = next.some((agent) => agent !== null);
  let by: string | null = !switched ? holder : hasMore ? null : "claude";
  return next.map((agent) => (by = agent ?? by));
}
