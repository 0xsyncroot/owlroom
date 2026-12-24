import type { CSSProperties } from "react";

/** `--person-1` … `--person-12` in theme.css. */
const COLORS = 12;

/** The colour the host gave a person, for text and filled shapes. Without
 *  one (an older host) nobody stands out. */
export function personColor(color: number | null | undefined): string {
  if (color == null || color < 0) return "var(--text-muted)";
  return `var(--person-${(color % COLORS) + 1})`;
}

/** With more people than colours, the second one of a colour gets a ring. */
export function hasPersonRing(color: number | null | undefined): boolean {
  return color != null && color >= COLORS;
}

export function personStyle(color: number | null | undefined): CSSProperties {
  return { "--person": personColor(color) } as CSSProperties;
}

/** "Mai Anh" → "MA", "Hung" → "H". Only the first where two don't fit. */
export function personInitials(name: string, only?: "one"): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const first = (word: string | undefined) => (word ? ([...word][0] ?? "") : "");
  const letters = first(words[0]) + (words.length > 1 && only !== "one" ? first(words.at(-1)) : "");
  return letters.toLocaleUpperCase() || "?";
}
