import type { ClaudeStartQuestion } from "../../types/claudeChat";

/** Which options trust the folder or not, or null when that isn't beyond doubt
 *  or the question is about something else ("trust" is also what else only the
 *  host may allow, like bypassed permissions): then Claude Code's own words
 *  have to be shown. */
export function trustOptions({
  kind,
  path,
  options,
}: ClaudeStartQuestion): { yes: string; no: string } | null {
  if (kind !== "trust" || !path || options.length !== 2) return null;
  const yes = options.find((o) => /^yes\b.*\btrust\b/i.test(o.trim()));
  const no = options.find((o) => /^no\b/i.test(o.trim()));
  return yes && no ? { yes, no } : null;
}
