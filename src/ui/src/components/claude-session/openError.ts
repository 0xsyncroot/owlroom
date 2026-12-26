import type { TFunction } from "i18next";
import i18n from "../../i18n";
import type { ClaudeSessionEnd } from "../../types/claudeSession";
import { blockText, isBlock } from "./agentBlock";

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** The machine that runs the session has a version without this call. */
export function isMissingOnHost(error: unknown): boolean {
  return /unknown method|command \w+ not found/i.test(errorText(error));
}

/** Claude shows a question that this app doesn't know. */
export function waitsInTerminal(error: unknown): boolean {
  return /waiting for an answer in its terminal/i.test(errorText(error));
}

/** The sentences of `claude_sessions/prompt.rs` and `src-server/connection.rs`
 *  that tell the person what to do, by the words that stay the same. */
const NOT_SENT: [RegExp, string][] = [
  [/waiting for an answer in its terminal/i, "claude_prompt_asks_there"],
  [/someone is typing in this session/i, "not_sent_typing"],
  // The line broke while the host was at it: it may have arrived.
  [/did not confirm the message|response channel closed|no response from the server/i, "not_sent_unconfirmed"],
  [/other messages go in first/i, "not_sent_busy"],
  [/claude is still starting/i, "not_sent_starting"],
  [/does not know this command of Claude Code/i, "not_sent_claude_command"],
  [/message is too long/i, "not_sent_too_long"],
  [/attach at most \d+ files/i, "not_sent_too_many_files"],
  [/claude (has ended|ended while starting)/i, "not_sent_ended"],
  [/session not found/i, "not_sent_unshared"],
  [/connection closed|not connected/i, "not_sent_offline"],
];

/** Why a message did not reach Claude, as a sentence of our own. */
export function notSentText(t: TFunction<"chat">, error: unknown, agent = "Claude"): string {
  const text = errorText(error);
  const known = NOT_SENT.find(([sentence]) => sentence.test(text));
  return t((known?.[1] ?? "claude_prompt_failed") as "claude_prompt_failed", { agent });
}

/** What a failed open means for the person. The texts are fixed by the Rust
 *  side, as they are for the chat's own error banner. */
export function classifyOpenError(error: unknown, isRemote: boolean): ClaudeSessionEnd {
  const message = errorText(error);
  if (/is not a Claude session/i.test(message)) return { kind: "other-agent" };
  if (/ is not installed\./.test(message)) return { kind: "missing-cli" };
  if (/^Claude is not signed in on this machine/.test(message)) return { kind: "signed-out", isRemote };
  if (isRemote && /unknown method|^update \S+ on .+ to open this session/i.test(message)) return { kind: "old-peer" };
  if (isRemote && /session not found/i.test(message)) return { kind: "unshared" };
  // Said here, since it shows in every list of sessions too.
  return { kind: "error", message: isBlock(message) ? blockText(i18n.getFixedT(null, "chat"), message) : message };
}
