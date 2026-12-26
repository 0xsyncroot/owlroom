import type { PendingClaudePrompt } from "../../stores/slices/claudeChatSlice";
import type { StoredAttachment } from "../../types/chat";
import type { ClaudeChatEntry, ClaudeComing, ClaudeHeld, ClaudePromptEntry, ClaudeQueued } from "../../types/claudeChat";

/** Enough to know a message again: Claude's record may hold more than what
 *  was typed, like the files that went with it. */
const KNOWN_BY = 60;

/** Claude has `+Mai` where a person wrote `@Mai`. */
export const plain = (text: string) => text.replace(/\s+/g, " ").trim().replace(/(^|[^\p{L}\p{N}@+])\+(?=\p{L})/gu, "$1@");

/** The messages Claude has not taken up yet, and the entries that are the
 *  others. */
export function stillPending(
  pending: PendingClaudePrompt[],
  entries: ClaudeChatEntry[],
): { left: PendingClaudePrompt[]; arrived: [PendingClaudePrompt, ClaudePromptEntry][] } {
  const taken = new Set<string>();
  const arrived: [PendingClaudePrompt, ClaudePromptEntry][] = [];
  const left = pending.filter((sent) => {
    const { text, after } = sent;
    const from = after === null ? 0 : entries.findIndex((e) => e.id === after) + 1;
    // Another conversation than the one it was sent to.
    if (after !== null && from === 0) return false;
    const start = plain(text).slice(0, KNOWN_BY);
    const entry = entries
      .slice(from)
      .find(
        (e): e is ClaudePromptEntry =>
          e.kind === "prompt" &&
          !taken.has(e.id) &&
          plain(e.text).includes(start) &&
          // Files alone have no text to know them by.
          (start !== "" || e.images > 0 || !!e.files?.length),
      );
    if (!entry) return true;
    taken.add(entry.id);
    arrived.push([sent, entry]);
    return false;
  });
  return { left: left.length === pending.length ? pending : left, arrived };
}

/** A message on its way. Only this window knows the files of its own. */
export interface OnItsWay extends ClaudeQueued {
  /** Claude has it in its own queue and takes it after this turn. */
  inQueue: boolean;
  /** Sent by this person. */
  own?: boolean;
  files?: StoredAttachment[];
  /** What is known of the files of somebody else's. */
  images?: number;
  names?: string[];
  /** The machine that runs the session keeps it until it can go in. */
  held?: ClaudeHeld | "side";
  /** What the machine or Claude's queue has, which is not always how it looks
   *  here. */
  asQueued?: string;
  /** The one of this window's own that it is. */
  pendingId?: string;
}

const ownOf = (by: string | undefined, ownId: string | null) =>
  by !== undefined && by === ownId ? { own: true } : {};

/** Everything that is on its way to Claude, each message once: the session
 *  tells what waits in Claude's own queue and what people have sent, this
 *  window what it just sent as the viewer `ownId`. */
export function onTheWay(
  pending: PendingClaudePrompt[],
  queued: ClaudeQueued[],
  coming: ClaudeComing[] = [],
  ownId: string | null = null,
): OnItsWay[] {
  const shown: OnItsWay[] = [
    ...queued.map((q) => ({ ...q, inQueue: true, asQueued: q.text, ...ownOf(q.by, ownId) })),
    ...coming.map(({ files, ...c }) => ({
      ...c,
      names: files,
      from: null,
      inQueue: false,
      ...(c.held && { asQueued: c.text }),
      ...ownOf(c.by, ownId),
    })),
  ];
  const left = shown.filter((q) => q.from === null);
  const fresh = pending.filter(({ id, text, files }) => {
    const start = plain(text).slice(0, KNOWN_BY);
    const isIt = (q: OnItsWay) => plain(q.text).includes(start);
    // Somebody else may have sent the same words.
    let at = left.findIndex((q) => q.by !== undefined && q.by === ownId && isIt(q));
    if (at < 0) at = left.findIndex((q) => (q.by === undefined || ownId === null) && isIt(q));
    if (at < 0) return true;
    const [ours] = left.splice(at, 1);
    delete ours.by;
    delete ours.sender;
    ours.own = true;
    ours.pendingId = id;
    if (!ours.inQueue) {
      // The session has the beginning of a long one, and no files.
      delete ours.images;
      delete ours.names;
      ours.text = text;
    }
    // As typed: the queue has the paths of the files in it.
    if (files) Object.assign(ours, { text, files });
    return false;
  });
  return [...shown, ...fresh.map(({ text, files }) => ({ text, from: null, files, inQueue: false, own: true }))];
}
