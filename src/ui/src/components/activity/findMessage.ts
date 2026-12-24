import type { SentMessage } from "../../stores/slices/claudeTeamSlice";
import type { ClaudeChatEntry, ClaudePromptEntry, ClaudeTextEntry } from "../../types/claudeChat";

/** Enough of a text to know it again: Claude's record may hold more. */
const KNOWN_BY = 60;
/** The two times come from different clocks of the same machine. */
const LEEWAY_MS = 10_000;

/** Claude Code reads `+Mai` where a person wrote `@Mai`. */
const plain = (text: string) =>
  text.replace(/(^|\s)\+(?=\S)/g, "$1@").replace(/\s+/g, " ").trim();

/**
 * The entry of the chat that is this message. `"older"`: not among these,
 * but an older one may be it. Null: it isn't in the conversation.
 *
 * Claude's id decides. A message sent while Claude was working has none
 * there, so it is known by its text: the first with that text since then.
 */
export function findMessage(
  entries: readonly ClaudeChatEntry[],
  message: SentMessage,
  hasMore: boolean,
): ClaudePromptEntry | "older" | null {
  const prompts = entries.filter((e): e is ClaudePromptEntry => e.kind === "prompt");
  const same = message.promptId && prompts.find((e) => e.prompt_id === message.promptId);
  if (same) return same;
  const since = message.atMs - LEEWAY_MS;
  if (hasMore && (entries.length === 0 || entries[0].at_ms >= since)) return "older";
  const start = plain(message.text).slice(0, KNOWN_BY);
  if (!start) return null;
  return (
    prompts.find(
      (e) =>
        e.at_ms >= since &&
        // With an id of its own it is another message.
        !(message.promptId && e.prompt_id) &&
        plain(e.text).startsWith(start),
    ) ?? null
  );
}

/** The same words with and without Markdown. */
export const wordsOf = (text: string) => plain(text.replace(/[*_`#>]+/g, "")).slice(0, KNOWN_BY);

/** The newest message or text of Claude's with `tag`, the first line of what
 *  somebody was tagged with. Null for a question that Claude still asks: that
 *  one stands at the end of the chat. */
export function findTagged(
  entries: readonly ClaudeChatEntry[],
  tag: string,
): ClaudePromptEntry | ClaudeTextEntry | null {
  const words = wordsOf(tag);
  if (!words) return null;
  for (let i = entries.length - 1; i >= 0; i--) {
    const entry = entries[i];
    if (entry.kind !== "prompt" && entry.kind !== "text") continue;
    if (entry.text.split("\n").some((line) => wordsOf(line).startsWith(words))) return entry;
  }
  return null;
}
