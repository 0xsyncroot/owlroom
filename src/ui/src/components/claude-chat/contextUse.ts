import type { ClaudeContextPart, ClaudeContextReport } from "../../types/claudeChat";

/** The parts of a report, as the panel shows them. */
export interface SortedParts {
  /** What fills the context, largest first. */
  filled: ClaudeContextPart[];
  /** What is left, and what Claude Code keeps free. */
  room: ClaudeContextPart[];
  /** Not in the context until Claude asks for it. */
  deferred: ClaudeContextPart[];
}

const isFree = (name: string) => /^free space/i.test(name);
const isBuffer = (name: string) => /buffer/i.test(name);

export function sortParts({ parts }: ClaudeContextReport): SortedParts {
  const deferred = parts.filter(({ name }) => /\(deferred\)/i.test(name));
  const room = parts.filter(({ name }) => isFree(name) || isBuffer(name));
  const filled = parts
    .filter((part) => !deferred.includes(part) && !room.includes(part))
    .sort((a, b) => b.tokens - a.tokens);
  return { filled, room: room.sort((a, b) => Number(isFree(a.name)) - Number(isFree(b.name))), deferred };
}

const COLORS: [RegExp, string][] = [
  [/^messages/i, "var(--tool-read)"],
  [/^system tools/i, "var(--tool-write)"],
  [/^mcp tools/i, "var(--tool-bash)"],
  [/^memory/i, "var(--tool-edit)"],
  [/^skills/i, "var(--tool-web)"],
  [/agents/i, "var(--tool-agent)"],
];

export function colorOf(name: string): string {
  if (isFree(name)) return "var(--divider)";
  if (isBuffer(name) || /\(deferred\)/i.test(name)) return "var(--text-faint)";
  return COLORS.find(([is]) => is.test(name))?.[1] ?? "var(--text-muted)";
}

/** Claude Code names ten and says how many more there are: "and 44 more". */
export function countOf(items: ClaudeContextPart[]): number {
  return items.reduce((sum, { name }) => sum + Number(/^and (\d+) more$/i.exec(name)?.[1] ?? 1), 0);
}

const STEPS = [100_000, 200_000, 300_000, 400_000, 500_000, 700_000, 1_000_000];

/** The sizes to choose from, with the one it has now. */
export function limitSteps(limit: number): number[] {
  return STEPS.includes(limit) ? STEPS : [...STEPS, limit].sort((a, b) => a - b);
}
