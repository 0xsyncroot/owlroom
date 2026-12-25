import type { ClaudeInstructions, Whose } from "../../types/claudeNotes";
import { relativeTimeFormat } from "../../utils/intlFormats";
import { errorText } from "../claude-session/openError";

export const INSTRUCTIONS_MODAL = "claudeInstructions";
export const MEMORY_MODAL = "claudeMemory";

/** What a person wrote and did not save yet. */
export type Drafts = Partial<Record<Whose, string>>;

export function changedOnes(files: ClaudeInstructions, drafts: Drafts): Whose[] {
  const all: Whose[] = ["project", "local", "user"];
  return all.filter((whose) => {
    const draft = drafts[whose];
    return draft !== undefined && files[whose] !== null && draft !== files[whose].text;
  });
}

/** Somebody else wrote to the file: see `notes.rs`. */
export const isChangedMeanwhile = (error: unknown): boolean =>
  /changed meanwhile/i.test(errorText(error));

const STEPS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365 * 86_400],
  ["month", 30 * 86_400],
  ["week", 7 * 86_400],
  ["day", 86_400],
  ["hour", 3600],
  ["minute", 60],
];

/** "8 minutes ago", in the language of the app. */
export function ago(ms: number, now: number, locale: string): string {
  const seconds = Math.max(0, (now - ms) / 1000);
  const format = relativeTimeFormat(locale, { numeric: "auto" });
  const [unit, length] = STEPS.find(([, length]) => seconds >= length) ?? ["second", seconds + 1];
  // "now" for less than a minute.
  return format.format(-Math.floor(seconds / length), unit);
}
