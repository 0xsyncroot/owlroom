/** `@Mai` in what people and Claude write. The same rules as `team_tags.rs`:
 *  a person's tag reaches Claude Code as `+Mai`, because it reads `@` as a
 *  file, and people always see `@Mai`. Both can be typed. */

export interface Tag {
  /** Where it stands, with its mark. */
  from: number;
  to: number;
  /** Index in the names. */
  who: number;
}

const MARK = /[@+]/;
const LETTER = /[\p{Alphabetic}\p{N}]/u;
/** A character with the accents that stand behind it on their own: "ệ" may be
 *  three of them, on a Mac or from another keyboard. */
const WITH_ACCENTS = /[^]\p{M}*/uy;
const ACCENT = /\p{M}/u;

/** The same letters, however they were typed. */
const alike = (text: string) => text.normalize("NFC").toLowerCase();

/** The people of `names` tagged in `text`, in order. Not in code, unless
 *  the text is known to have none. */
export function findTags(text: string, names: readonly string[], noCode = false): Tag[] {
  if (names.length === 0 || !MARK.test(text)) return [];
  const longestFirst = names
    .map((name, who) => ({ name: [...alike(name)], who }))
    .filter(({ name }) => name.length > 0)
    .sort((a, b) => b.name.length - a.name.length);
  const code = noCode ? [] : codeRanges(text);
  const tags: Tag[] = [];
  const marks = /[@+]/g;
  for (let mark = marks.exec(text); mark; mark = marks.exec(text)) {
    const from = mark.index;
    const before = characterBefore(text, from);
    if (LETTER.test(before) || MARK.test(before)) continue;
    if (code.some(([start, end]) => from >= start && from < end)) continue;
    for (const { name, who } of longestFirst) {
      const to = endOfName(text, from + 1, name);
      if (to === null) continue;
      tags.push({ from, to, who });
      break;
    }
  }
  return tags;
}

/** `text` as people see it. */
export function forPeople(text: string, names: readonly string[]): string {
  let shown = text;
  for (const { from } of findTags(text, names)) {
    shown = `${shown.slice(0, from)}@${shown.slice(from + 1)}`;
  }
  return shown;
}

/** `text` without the tags of people: what is left after `@` are files. */
export function withoutTags(text: string, names: readonly string[]): string {
  let left = text;
  for (const { from, to } of findTags(text, names).reverse()) {
    left = left.slice(0, from) + left.slice(to);
  }
  return left;
}

/** The whole character, also one of two units, without its accents. */
function characterBefore(text: string, at: number): string {
  for (let end = at; end > 0; ) {
    const character = [...text.slice(Math.max(0, end - 2), end)].at(-1)!;
    if (!ACCENT.test(character)) return character;
    end -= character.length;
  }
  return "";
}

/** Where `name` ends that starts at `from`, whatever the case, as a whole word. */
function endOfName(text: string, from: number, name: string[]): number | null {
  let at = from;
  for (let i = 0; i < name.length; ) {
    WITH_ACCENTS.lastIndex = at;
    const [typed] = WITH_ACCENTS.exec(text) ?? [];
    if (typed === undefined) return null;
    for (const character of alike(typed)) {
      if (character !== name[i++]) return null;
    }
    at += typed.length;
  }
  return endsWord(text.slice(at, at + 4)) ? at : null;
}

/** `@Mai.` ends a sentence, `@Mai.md` and `@Mai-notes` are files. */
function endsWord(after: string): boolean {
  const [next, then] = [...after];
  if (next === undefined) return true;
  if (".-/\\:".includes(next)) return then === undefined || !LETTER.test(then);
  return !LETTER.test(next) && next !== "_";
}

/** Fenced blocks and `inline code`. An unclosed fence reaches the end; an
 *  unclosed backtick is only a backtick. */
function codeRanges(text: string): [number, number][] {
  const ranges: [number, number][] = [];
  let from = 0;
  for (let open = text.indexOf("`"); open >= 0; open = text.indexOf("`", from)) {
    const [ticks] = /^`+/.exec(text.slice(open))!;
    const inside = open + ticks.length;
    const fence = ticks.length >= 3;
    const close = text.indexOf(ticks, inside);
    if (close < 0 && fence) return [...ranges, [open, text.length]];
    const end = close + ticks.length;
    if (close >= 0 && (fence || !text.slice(inside, end).includes("\n"))) {
      ranges.push([open, end]);
      from = end;
    } else {
      from = inside;
    }
  }
  return ranges;
}
