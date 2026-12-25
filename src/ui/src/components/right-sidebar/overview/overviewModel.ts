import type { TrackedTask } from "../../../hooks/useTaskTracker";
import type { ClaudeChatEntry, ClaudeToolEntry } from "../../../types/claudeChat";
import type { ClaudeTask } from "../../../types/claudeOverview";
import { groupTurns } from "../../claude-chat/turns";

/** Rows a section shows before "Show more". */
export const FEW = 4;

/** The part of a longer list to show first: from the one that counts now. */
export function fewAround<T>(items: readonly T[], at: number): readonly T[] {
  if (items.length <= FEW) return items;
  // One finished one before it says where the list is.
  const from = Math.min(Math.max(0, at - 1), items.length - FEW);
  return items.slice(from, from + FEW);
}

/** Characters that stay at the end of a long name: ".test.ts" and a bit. */
const NAME_END = 14;

/** A path in three parts: the folder gives way first, then the start of the
 *  name, never its end. */
export function cutPath(path: string): { folder: string; name: string; end: string } {
  const at = Math.max(path.lastIndexOf("/", path.length - 2), path.lastIndexOf("\\", path.length - 2));
  const folder = at <= 0 ? "" : path.slice(0, at);
  const name = path.slice(folder.length);
  if (name.length <= NAME_END * 2) return { folder, name: "", end: name };
  return { folder, name: name.slice(0, -NAME_END), end: name.slice(-NAME_END) };
}

/** The user's own folder, on this machine or on another one. */
const HOME = /^(?:[a-z]:[\\/]users[\\/][^\\/]+|\/home\/[^/]+|\/users\/[^/]+|\/root)(?=[\\/]|$)/i;

/** A file as people know it: from the project's folder, else from their own. */
export function shortPath(path: string, folder: string): string {
  const rest = folder && path.startsWith(folder) ? path.slice(folder.length) : "";
  return /^[\\/]/.test(rest) ? rest.slice(1) : path.replace(HOME, "~");
}

/** Where a project's folder is, without the part its name says already:
 *  "~/develop" for "co-claude" in /home/me/develop/co-claude. */
export function folderAbove(path: string, project: string | undefined): string {
  const { folder } = cutPath(path);
  const last = path.slice(folder.length).replace(/^[\\/]|[\\/]$/g, "");
  const said = !!folder && !!project && project.split("/").at(-1) === last;
  return (said ? folder : path).replace(HOME, "~");
}

/** The Linux system in WSL that a folder on Windows belongs to. */
export function wslSystem(path: string | null | undefined): string | null {
  return path?.match(/^\\\\wsl(?:\.localhost|\$)\\([^\\]+)/i)?.[1] ?? null;
}

const slashes = (path: string) => path.replaceAll("\\", "/");

/** A path as the tabs name it, or null for one outside the project. */
export function insideProject(path: string, root: string | null): string | null {
  const full = slashes(path);
  if (!/^(\/|[a-z]:\/)/i.test(full)) return full.replace(/^\.\//, "");
  if (!root) return null;
  const base = `${slashes(root).replace(/\/+$/, "")}/`;
  // Windows doesn't tell upper from lower case, and says "C:" or "c:".
  const same = /^[a-z]:/i.test(base)
    ? full.toLowerCase().startsWith(base.toLowerCase())
    : full.startsWith(base);
  return same ? full.slice(base.length) : null;
}

export function splitTasks(tasks: readonly ClaudeTask[]): {
  running: ClaudeTask[];
  finished: ClaudeTask[];
} {
  return {
    running: tasks
      .filter((task) => task.status === "running")
      .sort((a, b) => b.started_ms - a.started_ms),
    finished: tasks
      .filter((task) => task.status !== "running")
      .sort((a, b) => (b.ended_ms ?? b.started_ms) - (a.ended_ms ?? a.started_ms)),
  };
}

const TASK_TOOLS = new Set(["TodoWrite", "TaskCreate", "TaskUpdate", "TaskStop"]);

export function taskCalls(entries: readonly ClaudeChatEntry[] | undefined): ClaudeToolEntry[] {
  return (entries ?? []).filter(
    (entry): entry is ClaudeToolEntry => entry.kind === "tool" && TASK_TOOLS.has(entry.name),
  );
}

/** Claude's checklist as it is now. */
export function checklistOf(calls: ClaudeToolEntry[]): TrackedTask[] {
  if (calls.length === 0) return [];
  const lists = groupTurns(calls).flatMap((turn) =>
    turn.blocks.flatMap((block) => (block.type === "tasks" ? [block.tasks] : [])),
  );
  return lists.at(-1) ?? [];
}
