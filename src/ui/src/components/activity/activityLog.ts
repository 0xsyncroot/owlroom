import type { Activity, ActivityPage } from "../../types/claudeActivity";
import type { SentPrompt } from "../../types/claudeSession";
import { foldText } from "../claude-session/sentPrompts";

/** The loaded part of what happened in a session, oldest first. */
export interface ActivityLog {
  entries: Activity[];
  /** There may be entries before the first one. */
  hasOlder: boolean;
}

/** Take in the newest page. Older pages stay when the two still connect. */
export function withNewestPage(log: ActivityLog | null, page: ActivityPage): ActivityLog {
  const fresh: ActivityLog = { entries: page.entries, hasOlder: page.more };
  if (!log || log.entries.length === 0 || page.entries.length === 0) return fresh;
  const known = new Set(log.entries.map((e) => e.id));
  const at = page.entries.findIndex((e) => known.has(e.id));
  // Nothing in common: what lies between isn't known.
  if (at < 0) return fresh;
  const first = log.entries.findIndex((e) => e.id === page.entries[0].id);
  if (first < 0) return fresh;
  return { entries: [...log.entries.slice(0, first), ...page.entries], hasOlder: log.hasOlder };
}

/** Put the page before `beforeId` in front, unless the log moved on. */
export function withOlderPage(
  log: ActivityLog | null,
  beforeId: string,
  page: ActivityPage,
): ActivityLog | null {
  if (!log || log.entries[0]?.id !== beforeId) return log;
  return { entries: [...page.entries, ...log.entries], hasOlder: page.more };
}

/** One more entry, at its time: those of several sessions may overtake each
 *  other on the way. */
export function withEntry(log: ActivityLog, entry: Activity): ActivityLog {
  const { entries, hasOlder } = log;
  const known = entries.findIndex((e) => e.id === entry.id);
  if (known >= 0) return { entries: entries.with(known, entry), hasOlder };
  let at = entries.length;
  while (at > 0 && entries[at - 1].at_ms > entry.at_ms) at -= 1;
  // It belongs to a page that isn't loaded.
  if (at === 0 && hasOlder) return log;
  return { entries: entries.toSpliced(at, 0, entry), hasOlder };
}

/** A message as a machine without the history call remembers it. */
export function fromSentPrompt(sessionId: string, prompt: SentPrompt): Activity {
  const known = prompt.name.trim() !== "";
  return {
    id: String(prompt.id),
    chat_session_id: sessionId,
    session_name: "",
    at_ms: prompt.sent_at_ms,
    who: known ? { name: prompt.name, role: prompt.role, from_host: false } : null,
    kind: "message",
    text: prompt.text,
    detail: null,
    prompt_id: null,
  };
}

export type ActivityFilter = "all" | "messages" | "decisions";

const MESSAGES = new Set(["message", "tag"]);
const DECISIONS = new Set(["answer", "plan_approved", "plan_sent_back", "allowed", "denied"]);

/** Whether it can be shown in the chat. A message that was sent while Claude
 *  was working is found there by its text. */
export function hasPlace(entry: Activity): boolean {
  return entry.prompt_id !== null || (MESSAGES.has(entry.kind) && entry.text !== "");
}

/** Same name and role, same person. "" for an unknown one. */
export function personKey({ who }: Pick<Activity, "who">): string {
  return who ? `${who.name}\n${who.role}` : "";
}

/** The names of those who were asked or tagged in it. */
export function askedNames({ kind, detail }: Pick<Activity, "kind" | "detail">): string[] {
  return kind === "tag" && detail ? detail.split(", ") : [];
}

/** Did it, or was asked in it. */
function concerns(entry: Activity, person: string): boolean {
  return (
    personKey(entry) === person ||
    (person !== "" && askedNames(entry).includes(person.split("\n")[0]))
  );
}

/** How much of a pairing is enough to tell two apart. */
const PAIRING_SHOWN = 8;

/** The start of the pairing that somebody came through, or null. */
export function shortPairing({ pairing }: Pick<Activity, "pairing">): string | null {
  return pairing ? pairing.slice(0, PAIRING_SHOWN) : null;
}

/** Only for a whole code as a row shows it: "add" or "42" is in many. */
function isPairing({ pairing }: Activity, words: string): boolean {
  return words.length >= PAIRING_SHOWN && !!pairing?.startsWith(words);
}

export interface ActivityWanted {
  filter: ActivityFilter;
  /** A `personKey`, or null for everybody. */
  person: string | null;
  query: string;
}

/** `labelOf` gives the words a row shows besides its text. */
export function wantedEntries(
  entries: readonly Activity[],
  { filter, person, query }: ActivityWanted,
  labelOf: (entry: Activity) => string,
): readonly Activity[] {
  const words = foldText(query.trim());
  if (filter === "all" && person === null && !words) return entries;
  const kinds = filter === "messages" ? MESSAGES : filter === "decisions" ? DECISIONS : null;
  return entries.filter(
    (entry) =>
      (!kinds || kinds.has(entry.kind)) &&
      (person === null || concerns(entry, person)) &&
      (!words ||
        isPairing(entry, words) ||
        foldText([labelOf(entry), entry.text, entry.detail].filter(Boolean).join("\n")).includes(
          words,
        )),
  );
}

export type ActivityRowData =
  | { type: "day"; key: string; atMs: number }
  | { type: "entry"; key: string; entry: Activity };

/** The rows of the list, newest first, with a heading above each day of this
 *  machine's calendar. */
export function rowsByDay(entries: readonly Activity[]): ActivityRowData[] {
  const rows: ActivityRowData[] = [];
  let day = "";
  for (const entry of entries.toReversed()) {
    const its = new Date(entry.at_ms).toDateString();
    if (its !== day) {
      day = its;
      rows.push({ type: "day", key: `day:${its}`, atMs: entry.at_ms });
    }
    rows.push({ type: "entry", key: entry.id, entry });
  }
  return rows;
}
