import type { PendingClaudePrompt } from "../../stores/slices/claudeChatSlice";
import type { StoredAttachment } from "../../types/chat";
import type { ClaudeChatEntry, ClaudePromptEntry, ClaudeQueued } from "../../types/claudeChat";

/** Enough to know a message again: Claude's record may hold more than what
 *  was typed, like the files that went with it. */
const KNOWN_BY = 60;

/** Claude has `+Mai` where a person wrote `@Mai`. */
const plain = (text: string) => text.replace(/\s+/g, " ").trim().replace(/(^|[^\p{L}\p{N}@+])\+(?=\p{L})/gu, "$1@");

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
  files?: StoredAttachment[];
}

/** Everything that is on its way to Claude, each message once: the session
 *  tells what waits in Claude's own queue, this window what it just sent. */
export function onTheWay(pending: PendingClaudePrompt[], queued: ClaudeQueued[]): OnItsWay[] {
  const shown: OnItsWay[] = queued.map((q) => ({ ...q, inQueue: true }));
  const left = shown.filter((q) => q.from === null);
  const fresh = pending.filter(({ text, files }) => {
    const start = plain(text).slice(0, KNOWN_BY);
    const at = left.findIndex((q) => plain(q.text).includes(start));
    if (at < 0) return true;
    // As typed: the queue has the paths of the files in it.
    if (files) Object.assign(left[at], { text, files });
    left.splice(at, 1);
    return false;
  });
  return [...shown, ...fresh.map(({ text, files }) => ({ text, from: null, files, inQueue: false }))];
}
