/**
 * xterm answers questions a program asks its terminal (what are you, where
 * is the cursor, which colours) by sending text as if it was typed. With
 * several people watching one session every window would answer, and a
 * window that redraws the past would answer again, and Claude would read
 * the extra answers as keys.
 */
const REPORTS = [
  /^\[[?>=]?[\d;]*c$/, // device attributes
  /^\[\??\d+;\d+(;\d+)?R$/, // cursor position
  /^\[\??\d*n$/, // device status
  /^\[\??[\d;]+\$y$/, // mode report
  /^\[\?\d+u$/, // keyboard protocol flags
  /^\[\d+(;\d+)*t$/, // window size
];

const ESC = "\x1b";
const STRING_END = `${ESC}\\`;

export function isTerminalReply(data: string): boolean {
  if (!data.startsWith(ESC)) return false;
  const body = data.slice(1);
  // Colours, then settings and version.
  if (body.startsWith("]")) return data.endsWith("\x07") || data.endsWith(STRING_END);
  if (body.startsWith("P")) return data.endsWith(STRING_END);
  return REPORTS.some((pattern) => pattern.test(body));
}

/** The window gained or lost focus. */
export function isFocusReport(data: string): boolean {
  return data === `${ESC}[I` || data === `${ESC}[O`;
}

export interface ReplyContext {
  /** The terminal is drawing output from before this window joined. */
  replaying: boolean;
  viewerIds: string[];
  ownId: string | null;
}

/** Whether data that xterm produced goes to Claude. */
export function shouldSend(data: string, { replaying, viewerIds, ownId }: ReplyContext): boolean {
  const alone = viewerIds.length <= 1;
  if (isFocusReport(data)) return !replaying && alone;
  if (!isTerminalReply(data)) return true;
  // Only the first viewer answers for everyone.
  return !replaying && (alone || viewerIds[0] === ownId);
}
