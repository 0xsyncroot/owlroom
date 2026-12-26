import type {
  ClaudeAsk,
  ClaudeChatChanged,
  ClaudeChatEntry,
  ClaudeChatPage,
  ClaudeComing,
  ClaudeContextUse,
  ClaudeLimit,
  ClaudeLiveChange,
  ClaudeLiveText,
  ClaudeOlderEntries,
  ClaudeQueued,
  ClaudeSideQuestion,
  ClaudeStartQuestion,
} from "../../types/claudeChat";

/** A session's conversation as this window knows it. */
export interface ClaudeChatState {
  /** `missing`: the machine that runs it has a version without the chat. */
  status: "loading" | "ready" | "missing" | "failed";
  epoch: number;
  seq: number;
  entries: ClaudeChatEntry[];
  hasMore: boolean;
  live: ClaudeLiveText | null;
  ask: ClaudeAsk | null;
  /** Asked in the terminal, outside the conversation. */
  question: ClaudeStartQuestion | null;
  side?: ClaudeSideQuestion | null;
  /** Sent, but Claude has not read it yet. */
  queued: ClaudeQueued[];
  /** Sent by anybody, and still on its way to Claude. */
  coming: ClaudeComing[];
  started: boolean;
  model: string | null;
  effort: string | null;
  permission_mode?: string | null;
  context?: ClaudeContextUse;
  moved_to?: { folder: string; branch: string | null };
  limit?: ClaudeLimit | null;
}

/** The conversation without what changes often: the text that is being written
 *  and how full it is are in the store, for the one place that shows each. */
export interface ShownChat extends Omit<ClaudeChatState, "live" | "seq" | "context"> {
  live: Pick<ClaudeLiveText, "message_id"> | null;
}

/** `before` while a person would see no difference, except in that text. */
export function shownChat(before: ShownChat | null, now: ClaudeChatState): ShownChat {
  if (!before) return now;
  const { live, seq: _, context: __, ...rest } = now;
  const same =
    before.live?.message_id === live?.message_id &&
    (Object.keys(rest) as (keyof typeof rest)[]).every((key) => before[key] === rest[key]);
  return same ? before : now;
}

export const EMPTY_CHAT: ClaudeChatState = {
  status: "loading",
  epoch: -1,
  seq: -1,
  entries: [],
  hasMore: false,
  live: null,
  ask: null,
  question: null,
  queued: [],
  coming: [],
  started: false,
  model: null,
  effort: null,
};

export interface Taken {
  chat: ClaudeChatState;
  /** Something was missed: ask for the conversation again. */
  again: boolean;
}

function upsert(entries: ClaudeChatEntry[], changes: ClaudeChatEntry[]): ClaudeChatEntry[] {
  if (changes.length === 0) return entries;
  const next = entries.slice();
  for (const change of changes) {
    // Changes are nearly always about the last few entries.
    let at = next.length - 1;
    while (at >= 0 && next[at].id !== change.id) at--;
    if (at >= 0) next[at] = change;
    else next.push(change);
  }
  return next;
}

/** The old one if the new one says the same: every event brings everything. */
const same = <T>(old: T, now: T): T =>
  old === now || JSON.stringify(old) === JSON.stringify(now) ? old : now;

/** With the report that came with an earlier event, while it is the newest. */
function takeContext(
  old: ClaudeContextUse | undefined,
  now: ClaudeContextUse | undefined,
): ClaudeContextUse | undefined {
  if (!now || !old || old.reported_at_ms !== now.reported_at_ms) return now;
  return same(old, { ...now, report: old.report ?? now.report });
}

/** The whole text after an event that may say only what was added to it.
 *  Undefined when this window doesn't have what it was added to. */
function takeLive(
  old: ClaudeLiveText | null,
  now: ClaudeLiveChange | null,
): ClaudeLiveText | null | undefined {
  if (now?.after === undefined) return now;
  const { message_id, after, text } = now;
  if (old?.message_id !== message_id || old.text.length !== after) return undefined;
  return text ? { message_id, text: old.text + text } : old;
}

export function takeEvent(chat: ClaudeChatState, event: ClaudeChatChanged): Taken {
  if (event.epoch !== chat.epoch) return { chat, again: true };
  if (event.seq <= chat.seq) return { chat, again: false };
  if (event.seq !== chat.seq + 1) return { chat, again: true };
  const live = takeLive(chat.live, event.live);
  if (live === undefined) return { chat, again: true };
  const { seq, ask, question = null, side = null, queued, coming = [], started, model, effort, permission_mode, context, moved_to, limit } = event;
  return {
    chat: {
      ...chat,
      seq,
      entries: upsert(chat.entries, event.upserts),
      live,
      ask: same(chat.ask, ask),
      question: same(chat.question, question),
      side: same(chat.side, side),
      queued: same(chat.queued, queued),
      coming: same(chat.coming, coming),
      started,
      model,
      effort,
      permission_mode,
      context: takeContext(chat.context, context),
      moved_to: same(chat.moved_to, moved_to),
      limit: same(chat.limit, limit),
    },
    again: false,
  };
}

/** The entries of a page after those that are known from `joint` on. What
 *  says the same stays the same object, the list too, so that going back to a
 *  session draws only what is new. */
function joined(
  old: ClaudeChatEntry[],
  joint: number,
  page: ClaudeChatEntry[],
): ClaudeChatEntry[] {
  const known = new Map(old.map((entry) => [entry.id, entry]));
  const all = [
    ...old.slice(0, Math.max(0, joint)),
    ...page.map((entry) => same(known.get(entry.id) ?? entry, entry)),
  ];
  return all.length === old.length && all.every((entry, i) => entry === old[i]) ? old : all;
}

/** Take a page that was asked for, and the events that came before it did.
 *  Older entries that were already loaded stay, so nothing jumps. */
export function takePage(
  before: ClaudeChatState | undefined,
  page: ClaudeChatPage,
  waiting: ClaudeChatChanged[],
): Taken {
  const { epoch, seq, has_more, entries, live, ask, question = null, side = null, queued, coming = [], started, model, effort, permission_mode, context, moved_to, limit } = page;
  const old = before?.epoch === epoch ? before : undefined;
  const joint = old && entries[0] ? old.entries.findIndex((e) => e.id === entries[0].id) : -1;
  let taken: Taken = {
    chat: {
      status: "ready",
      epoch,
      seq,
      entries: old ? joined(old.entries, joint, entries) : entries,
      hasMore: old && joint >= 0 ? old.hasMore : has_more,
      live,
      ask: old ? same(old.ask, ask) : ask,
      question: old ? same(old.question, question) : question,
      side: same(old?.side, side),
      queued: old ? same(old.queued, queued) : queued,
      coming: old ? same(old.coming, coming) : coming,
      started,
      model,
      effort,
      permission_mode,
      context: takeContext(old?.context, context),
      moved_to: same(old?.moved_to, moved_to),
      limit: same(old?.limit, limit),
    },
    again: false,
  };
  for (const event of waiting) {
    // An event of the conversation before this one.
    if (event.epoch < epoch) continue;
    taken = takeEvent(taken.chat, event);
    if (taken.again) break;
  }
  return taken;
}

export function takeOlder(
  chat: ClaudeChatState,
  epoch: number,
  older: ClaudeOlderEntries,
): ClaudeChatState {
  if (chat.epoch !== epoch) return chat;
  const known = new Set(chat.entries.map((e) => e.id));
  const fresh = older.entries.filter((e) => !known.has(e.id));
  return {
    ...chat,
    entries: fresh.length > 0 ? [...fresh, ...chat.entries] : chat.entries,
    // A page with nothing new can't lead any further.
    hasMore: older.has_more && fresh.length > 0,
  };
}

/** What stays in memory of a conversation that is not on screen. */
export function shortened(chat: ClaudeChatState, keep: number): ClaudeChatState {
  return chat.entries.length <= keep
    ? chat
    : { ...chat, entries: chat.entries.slice(-keep), hasMore: true };
}
