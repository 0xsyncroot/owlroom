import { useAppStore } from "../../stores/useAppStore";
import type { TeamMember } from "../../types/claudeTeam";

export const PERSON_MODAL = "person";

export interface PersonModalData {
  member: TeamMember;
}

/** Everybody changes their own name and emoji. Whoever sits at the machine
 *  that is shared does it for all: `connectionId` is null there. */
export function mayEdit(member: TeamMember, connectionId: string | null): boolean {
  return member.is_you || connectionId === null;
}

export function editPerson(member: TeamMember): void {
  useAppStore.getState().openModal(PERSON_MODAL, { member } satisfies PersonModalData);
}

/** Easy to tell apart at 16 pixels, and in every system font. */
export const EMOJIS = [
  "🦊", "🐼", "🐯", "🦁", "🐸", "🐵", "🐧", "🦉",
  "🐙", "🐳", "🦄", "🐝", "🌵", "🌻", "🍀", "🍎",
  "🍋", "☕", "🍕", "⭐", "🔥", "🚀", "🎯", "🎧",
] as const;

const PICTURE = /\p{Extended_Pictographic}|\p{Regional_Indicator}/u;

/** The last emoji of what was typed: a new one replaces the one before. */
export function lastEmoji(text: string): string {
  const letters = new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(text);
  return [...letters].map((one) => one.segment).filter((one) => PICTURE.test(one)).at(-1) ?? "";
}
