import type { TFunction } from "i18next";
import type { TrackedTask } from "../../hooks/useTaskTracker";
import type { ClaudeToolEntry } from "../../types/claudeChat";
import type { ClaudeRetry } from "../../types/claudeSession";
import { parseToolInput } from "../../utils/toolInput";
import { parseMcpToolName } from "../chat/mcpToolName";
import { isOver, type Turn, type WorkEntry } from "./turns";
import { oneLine, titleOf, workKind } from "./workSummary";

// What Claude does at this moment, for the line at the end of the chat and
// for everything that lists sessions.

/** One call that runs. */
export interface Step {
  name: string;
  /** "Edit: /a/hub.rs" */
  title: string;
  /** What Claude itself says it is for. */
  about?: string | null;
}

const lastPart = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? "";

/** "Removing the toolchain", "Editing hub.rs". "Working" for none. */
export function stepText(t: TFunction<"chat">, step: Step | null): string {
  if (!step) return t("claude_chat_doing_nothing_else");
  const kind = workKind(step.name);
  const about = step.about ? oneLine(step.about) : "";
  if (about && (kind === "command" || kind === "agent")) return about;
  const title = oneLine(titleOf({ name: step.name, title: step.title, input: "" }));
  switch (kind) {
    case "edit":
    case "create":
    case "read": {
      const name = lastPart(title);
      return name ? t(`claude_chat_now_${kind}`, { name }) : t(`claude_chat_doing_${kind}`, { count: 1 });
    }
    case "command":
      return title ? t("claude_chat_now_command", { name: title }) : t("claude_chat_doing_command", { count: 1 });
    case "search":
      return t("claude_chat_now_search");
    case "other":
      return t("claude_chat_now_other", { name: parseMcpToolName(step.name)?.tool ?? step.name });
    default:
      return t(`claude_chat_doing_${kind}`, { count: 1 });
  }
}

/** "529 Overloaded. Claude is trying again (3/10)" */
export function retryText(t: TFunction<"chat">, agent: string, { why, attempt }: ClaudeRetry): string {
  const text = t("claude_chat_retrying", { why, agent });
  return attempt ? `${text} (${attempt})` : text;
}

export function stepOf(entry: ClaudeToolEntry): Step {
  const about = parseToolInput(entry.input)?.description;
  return { name: entry.name, title: entry.title, about: typeof about === "string" ? about : null };
}

/** Several at once: the newest, and how many more. Alike ones are counted. */
export function runningText(t: TFunction<"chat">, running: ClaudeToolEntry[]): { text: string; more: number } {
  const newest = running.at(-1);
  if (!newest) return { text: stepText(t, null), more: 0 };
  const step = stepOf(newest);
  const kind = workKind(newest.name);
  if (running.length > 1 && !step.about && running.every((e) => workKind(e.name) === kind)) {
    return { text: t(`claude_chat_doing_${kind}`, { count: running.length }), more: 0 };
  }
  return { text: stepText(t, step), more: running.length - 1 };
}

const isRunning = (entry: { kind: string; status?: string }): entry is ClaudeToolEntry =>
  entry.kind === "tool" && entry.status === "running";

export interface Now {
  running: ClaudeToolEntry[];
  /** What the line opens to. */
  steps: WorkEntry[];
  /** Since when it is what it is. */
  since: number | null;
}

/** What a turn that goes on is doing. The steps after its last text are part
 *  of the line at the end; while Claude writes they stay above its words. */
export function nowOf(turn: Turn | undefined, writing: boolean): Now {
  if (!turn) return { running: [], steps: [], since: null };
  const running = turn.blocks.flatMap((b) => (b.type === "work" ? b.entries.filter(isRunning) : []));
  const last = turn.blocks.at(-1);
  const recent = !writing && last?.type === "work" ? last.entries : [];
  const steps = [...recent, ...running.filter((entry) => !recent.includes(entry))];
  const end = turn.entries.at(-1);
  const since =
    running.at(-1)?.at_ms ?? (end ? end.at_ms + (end.kind === "tool" ? (end.duration_ms ?? 0) : 0) : null);
  return { running, steps, since };
}

/** Claude's list of tasks, while something on it is open. */
export function tasksOf(turns: Turn[]): { id: string; tasks: TrackedTask[] } | null {
  for (let i = turns.length - 1; i >= 0; i--) {
    const block = turns[i].blocks.find((b) => b.type === "tasks");
    if (block?.type !== "tasks") continue;
    // One that this turn finished stays until the turn is over.
    return i === turns.length - 1 || !isOver(block.tasks) ? block : null;
  }
  return null;
}
