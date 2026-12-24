import type { TFunction } from "i18next";
import type { IconName } from "../ui";
import type { ClaudePeerEntry, ClaudeToolEntry } from "../../types/claudeChat";
import { parseToolInput } from "../../utils/toolInput";
import { parseMcpToolName } from "../chat/mcpToolName";
import { resolveToolSummary } from "../chat/toolMetadata";
import { toolGlyphName } from "../chat/toolGlyph";
import type { WorkEntry } from "./turns";

/** The kinds of things Claude does, in the order they are told. */
const KINDS = [
  "received", "task", "edit", "create", "command", "agent", "read", "search", "web", "sent", "open", "other",
] as const;
export type WorkKind = (typeof KINDS)[number];
/** What came in is no tool. */
type ToolKind = Exclude<WorkKind, "received" | "task">;

const KIND_BY_GLYPH: Partial<Record<IconName, ToolKind>> = {
  "file-edit": "edit",
  "file-new": "create",
  terminal: "command",
  "sub-agent": "agent",
  workflow: "agent",
  "file-text": "read",
  search: "search",
  web: "web",
};

const SHELLS = new Set(["PowerShell"]);

/** The tool a lead opens another session with. */
const OPENS_SESSION = "open_session";

export function workKind(toolName: string): ToolKind {
  if (toolName === "SendMessage") return "sent";
  if (parseMcpToolName(toolName)?.tool === OPENS_SESSION) return "open";
  if (SHELLS.has(toolName)) return "command";
  return KIND_BY_GLYPH[toolGlyphName(toolName)] ?? "other";
}

/** What of its input a call is about, so that two edits of one file count
 *  as one file. */
function subject(entry: ClaudeToolEntry, kind: WorkKind): string {
  if (kind === "edit" || kind === "create" || kind === "read") {
    const input = parseToolInput(entry.input);
    const path = input?.file_path ?? input?.notebook_path ?? input?.path;
    if (typeof path === "string") return path;
    // A shortened input can't be read, but its title names the file.
    if (entry.title) return entry.title;
  }
  return entry.id;
}

/** A running number instead of a name says nothing to a person. */
const NUMBER = /^(?=.*\d)[a-z]?[0-9a-f][0-9a-f-]{7,}$/i;

/** Who a message is for or from, null for an agent without a name. */
export function agentName(name: unknown): string | null {
  const known = typeof name === "string" ? name.trim() : "";
  return known && !NUMBER.test(known) ? known : null;
}

/** Written by a session whose name this person may not know: its machine
 *  sends an empty one. */
export const isHiddenSession = ({ from, agent }: Pick<ClaudePeerEntry, "from" | "agent">) =>
  !agent && !from.trim();

export interface SentMessage {
  to: string | null;
  text: string;
}

export function sentMessage(entry: ClaudeToolEntry): SentMessage {
  const input = parseToolInput(entry.input);
  const { to, message, summary } = input ?? {};
  const words = typeof message === "string" ? message : typeof summary === "string" ? summary : "";
  return { to: agentName(to), text: words };
}

/** The end of what `open_session` answers: `lead_tool.rs`. */
const NAME_IT_GOT = /Its name is "(.+)"\.\s*$/;

/** A second "Analysis" is opened as "Analysis 2": only the answer tells. */
export function openedSession(entry: ClaudeToolEntry): string {
  const got = NAME_IT_GOT.exec(entry.result ?? "")?.[1];
  if (got) return got;
  const name = parseToolInput(entry.input)?.name;
  return typeof name === "string" ? name : "";
}

export interface WorkCounts {
  kinds: { kind: WorkKind; count: number }[];
  failed: number;
  /** Everybody the messages went to. */
  receivers: (string | null)[];
}

export function countWork(entries: WorkEntry[]): WorkCounts {
  const seen = new Map<WorkKind, Set<string>>();
  let failed = 0;
  const receivers = new Set<string | null>();
  for (const entry of entries) {
    if (entry.kind === "thinking") continue;
    const kind =
      entry.kind === "peer" ? "received" : entry.kind === "task" ? "task" : workKind(entry.name);
    if (entry.kind !== "peer" && entry.status === "failed") failed++;
    if (kind === "sent" && entry.kind === "tool") receivers.add(sentMessage(entry).to);
    const subjects = seen.get(kind) ?? new Set();
    seen.set(kind, subjects.add(entry.kind === "tool" ? subject(entry, kind) : entry.id));
  }
  const created = seen.get("create");
  const edited = seen.get("edit");
  // A file that was made and then edited is a new file.
  if (created && edited) {
    for (const path of created) edited.delete(path);
    if (edited.size === 0) seen.delete("edit");
  }
  return {
    kinds: KINDS.flatMap((kind) => {
      const subjects = seen.get(kind);
      return subjects ? [{ kind, count: subjects.size }] : [];
    }),
    failed,
    receivers: [...receivers],
  };
}

function capitalized(text: string, lang: string): string {
  const [first = ""] = text;
  return first.toLocaleUpperCase(lang) + text.slice(first.length);
}

/** "Edited 2 files, ran a command" */
export function workLabel(t: TFunction<"chat">, lang: string, counts: WorkCounts): string {
  if (counts.kinds.length === 0) return t("claude_chat_thought");
  const parts = counts.kinds.map(({ kind, count }) => {
    if (kind !== "sent" || counts.receivers.length !== 1) {
      return t(`claude_chat_did_${kind}`, { count });
    }
    const [name] = counts.receivers;
    return name ? t("claude_chat_messaged", { count, name }) : t("claude_chat_messaged_agent", { count });
  });
  return capitalized(parts.join(t("claude_chat_list_comma")), lang);
}

/** "Bash: npm test" → "npm test" */
export function titleOf(entry: Pick<ClaudeToolEntry, "name" | "title" | "input">): string {
  const title = entry.title.startsWith(`${entry.name}: `)
    ? entry.title.slice(entry.name.length + 2)
    : entry.title === entry.name
      ? ""
      : entry.title;
  return title || resolveToolSummary(entry.name, entry.input).summary;
}

const FIRST_WORDS = 200;
export const oneLine = (text: string) => text.replace(/\s+/g, " ").trim().slice(0, FIRST_WORDS);

/** The marks of Markdown say nothing where nothing is drawn with them. */
const plainLine = (text: string) => oneLine(text.replace(/\*\*|`+|^#+\s/gm, ""));

/** One thing alone can say what it was. Null when only its kind is known. */
export function singleLabel(t: TFunction<"chat">, entry: WorkEntry): string | null {
  switch (entry.kind) {
    case "thinking":
      return null;
    case "peer": {
      const name = agentName(entry.from);
      const text = plainLine(entry.text);
      if (isHiddenSession(entry)) return t("claude_chat_message_from_another_session", { text });
      return name
        ? t("claude_chat_message_from", { name, text })
        : t("claude_chat_message_from_agent", { text });
    }
    case "task":
      return t(`claude_chat_background_${entry.status}`, { title: oneLine(entry.title) });
    case "tool":
      if (workKind(entry.name) === "command") {
        const about = parseToolInput(entry.input)?.description;
        return oneLine(typeof about === "string" && about ? about : titleOf(entry)) || null;
      }
      if (workKind(entry.name) === "open") {
        const name = openedSession(entry);
        return name && entry.status === "done" ? t("claude_chat_opened_session", { name }) : null;
      }
      return null;
  }
}
