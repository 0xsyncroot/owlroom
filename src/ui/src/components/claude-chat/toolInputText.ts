import type { ClaudeAsk } from "../../types/claudeChat";
import { parseToolInput, type ToolInputRecord } from "../../utils/toolInput";
import { summarizeToolActivityEdit, type EditFileStat } from "../chat/editActivitySummary";

/** In these tools `description` only says what the command is for. */
const SHELLS = new Set(["Bash", "PowerShell"]);
/** By tool: the fields its diff shows. */
const IN_DIFF: Record<string, readonly string[]> = {
  Edit: ["old_string", "new_string"],
  Write: ["content"],
};

function fieldLines(input: ToolInputRecord, skip: (key: string) => boolean): string {
  return Object.entries(input)
    .filter(([key]) => !skip(key))
    .map(([key, value]) => {
      const text = typeof value === "string" ? value : JSON.stringify(value, null, 2);
      return text.includes("\n") ? `${key}:\n${text}` : `${key}: ${text}`;
    })
    .join("\n");
}

/** What went into a tool: a command as it is typed, with everything that
 *  changes how it runs below; else all fields. */
export function readableInput(json: string, tool: string): string {
  const input = parseToolInput(json);
  if (!input) return json === "{}" ? "" : json;
  const { command } = input;
  if (typeof command !== "string") return fieldLines(input, () => false);
  const said = (key: string) => key === "command" || (SHELLS.has(tool) && key === "description");
  const others = Object.keys(input).filter((key) => !said(key));
  // How long it may take alone changes nothing about what it does.
  if (others.every((key) => key === "timeout")) return command;
  return `${command}\n\n${fieldLines(input, said)}`;
}

/** Characters that hide or reorder text are written out: a person decides by
 *  what they see. */
export function showHidden(text: string): string {
  return text
    .replace(/\r\n/g, "\n")
    .replace(/[^\S \n\t]|\p{Cf}|\p{Cc}/gu, (c) =>
      c === "\n" || c === "\t" ? c : `\\u{${c.codePointAt(0)!.toString(16).toUpperCase()}}`,
    );
}

/** Everything a person allows with one click, never a part of it. */
export function permissionContent(ask: ClaudeAsk): { text: string; diff: EditFileStat | null } {
  const { tool, input: json } = ask;
  if (!json || !tool) return { text: showHidden(ask.detail ?? ""), diff: null };
  const input = parseToolInput(json);
  const changed = IN_DIFF[tool] ?? [];
  const file = input && changed.length > 0 ? wholeDiff(tool, json) : null;
  if (!input || !file || changed.some((key) => hides(input[key]))) {
    return { text: showHidden(readableInput(json, tool)), diff: null };
  }
  return { text: showHidden(fieldLines(input, (key) => changed.includes(key))), diff: file };
}

/** What a plan asks to be allowed beside itself, one line each: Claude Code
 *  hands it over as JSON. */
export function planExtras(detail: string | null): string[] {
  if (!detail?.trim()) return [];
  const input = parseToolInput(detail);
  if (!input) return showHidden(detail).split("\n");
  const { allowedPrompts, ...rest } = input;
  const asked = Array.isArray(allowedPrompts) ? allowedPrompts : [];
  const readable = asked.every(
    (one): one is { tool: string; prompt: string } =>
      typeof one?.tool === "string" &&
      typeof one.prompt === "string" &&
      Object.keys(one).length === 2,
  );
  const lines = readable
    ? asked.map(({ tool, prompt }) => `${tool}: ${prompt}`)
    : fieldLines({ allowedPrompts }, () => false).split("\n");
  if (asked.length === 0 && allowedPrompts !== undefined && !Array.isArray(allowedPrompts)) {
    lines.push(...fieldLines({ allowedPrompts }, () => false).split("\n"));
  }
  if (Object.keys(rest).length > 0) lines.push(...fieldLines(rest, () => false).split("\n"));
  return lines.map(showHidden);
}

/** The change as a diff; null when it is longer than a diff shows. */
function wholeDiff(tool: string, input: string): EditFileStat | null {
  const edit = summarizeToolActivityEdit({
    toolUseId: "",
    toolName: tool,
    inputJson: input,
    resultText: "",
    collapsed: true,
    summary: "",
  });
  const file = edit?.files[0];
  if (!file) return null;
  const shown = file.previewLines.filter((l) => l.type === "added" || l.type === "removed").length;
  return shown > 0 && shown === file.added + file.removed ? file : null;
}

const NUMBERED = /^ *\d+[→\t]/;

/** The text of a file as it is, without the numbers Claude Code puts before
 *  its lines. */
export function withoutLineNumbers(text: string): string {
  const lines = text.split("\n");
  return lines.every((line) => NUMBERED.test(line))
    ? lines.map((line) => line.replace(NUMBERED, "")).join("\n")
    : text;
}

const hides = (value: unknown) =>
  typeof value !== "string" || showHidden(value) !== value.replace(/\r\n/g, "\n");
