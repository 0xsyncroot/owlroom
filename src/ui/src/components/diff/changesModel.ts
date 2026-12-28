import type {
  CommitEntry,
  DiffFile,
  DiffHunk,
  DiffLayer,
  DiffLine,
  StagedDiffFiles,
} from "../../types/diff";

/** Which changes are shown together. */
export type ChangeRange = "all" | "uncommitted" | "committed" | "commit";

/** One changed file, and between what it changed. */
export interface Change {
  file: DiffFile;
  layer: DiffLayer | null;
  commit: string | null;
}

export interface ChangeLists {
  files: DiffFile[];
  staged: StagedDiffFiles | null;
  commits: CommitEntry[] | null;
}

export function rangeOf(layer: DiffLayer | null, commit: string | null): ChangeRange {
  if (commit) return "commit";
  if (layer === null) return "all";
  return layer === "committed" ? "committed" : "uncommitted";
}

export function changesIn(
  range: ChangeRange,
  { files, staged, commits }: ChangeLists,
  commit: string | null,
): Change[] {
  const of = (list: DiffFile[] | undefined, layer: DiffLayer | null): Change[] =>
    (list ?? []).map((file) => ({ file, layer, commit: null }));
  switch (range) {
    case "all":
      return of(files, null);
    case "committed":
      return of(staged?.committed, "committed");
    case "uncommitted":
      return [
        ...of(staged?.staged, "staged"),
        ...of(staged?.unstaged, "unstaged"),
        ...of(staged?.untracked, "untracked"),
      ];
    case "commit": {
      const entry = commits?.find(({ hash }) => hash === commit);
      return of(entry?.files, "committed").map((change) => ({ ...change, commit }));
    }
  }
}

export const changeKey = ({ file, layer, commit }: Change) =>
  [file.path, layer ?? "", commit ?? ""].join("\n");

/** Nothing to compare it with: all of it is new. */
export const isNew = ({ file, layer }: Change) => file.status === "Added" || layer === "untracked";

/** Whether the file on the disk is what the change ends in, so that the lines
 *  around it can be read from there. */
export const endsOnDisk = ({ file, layer, commit }: Change) =>
  commit === null && layer !== "committed" && layer !== "staged" && file.status !== "Deleted";

/** The function or section that git names after the numbers of a hunk. */
export function placeOf(header: string): string {
  return /^@@.*?@@\s?(.*)$/.exec(header)?.[1].trim() ?? "";
}

/** What of the new file lies between two hunks: its first line, how many, and
 *  how far the old numbers are from the new ones. */
export interface Gap {
  from: number;
  count: number;
  toOld: number;
}

// A side without lines names the line before the change.
const lastNew = (hunk: DiffHunk) =>
  hunk.lines.reduce((last, line) => line.new_line_number ?? last, hunk.new_start);
const lastOld = (hunk: DiffHunk) =>
  hunk.lines.reduce((last, line) => line.old_line_number ?? last, hunk.old_start);

/** The unchanged lines before each hunk. */
export function gapsBefore(hunks: DiffHunk[]): Gap[] {
  return hunks.map((hunk, i) => {
    const from = i === 0 ? 1 : lastNew(hunks[i - 1]) + 1;
    // A hunk without lines of the new file starts after the line it names.
    const start = hunk.lines.find((line) => line.new_line_number !== null)?.new_line_number;
    const next = start ?? hunk.new_start + 1;
    return { from, count: Math.max(0, next - from), toOld: i === 0 ? 0 : oldAfter(hunks[i - 1]) };
  });
}

const oldAfter = (hunk: DiffHunk) => lastOld(hunk) - lastNew(hunk);

/** What comes after the last hunk, in a file of so many lines. */
export function gapAfter(hunks: DiffHunk[], lines: number): Gap {
  const last = hunks.at(-1);
  if (!last) return { from: 1, count: 0, toOld: 0 };
  const from = lastNew(last) + 1;
  return { from, count: Math.max(0, lines - from + 1), toOld: oldAfter(last) };
}

export const unchanged = (content: string, line: number, toOld: number): DiffLine => ({
  line_type: "Context",
  content,
  old_line_number: line + toOld,
  new_line_number: line,
});

/** Letters of a line that are shown. One line may be a whole file: a script
 *  that was made small, or a picture written as text. */
const LONG_LINE = 2000;

/** A line as it is shown. */
export interface ShownLine extends DiffLine {
  /** So many letters were left out at its end. */
  more?: number;
}

export function shownLine(line: DiffLine): ShownLine {
  const { length } = line.content;
  if (length <= LONG_LINE) return line;
  // Not through the middle of an emoji.
  const isPair = /[\uD800-\uDBFF]/.test(line.content[LONG_LINE - 1]);
  const end = isPair ? LONG_LINE - 1 : LONG_LINE;
  return { ...line, content: line.content.slice(0, end), more: length - end };
}

/** How many lines a change adds and removes, for one that git doesn't count:
 *  a new file. */
export const countChanged = (hunks: DiffHunk[]) =>
  hunks.reduce(
    (sum, { lines }) => sum + lines.filter(({ line_type }) => line_type !== "Context").length,
    0,
  );

export type Span = [start: number, end: number];

const WORD = /[\p{L}\p{N}_]+|\s+|./gu;

/** Where a line and the one it became differ, in whole words. Nothing when
 *  they have too little in common to be the same line. */
export function changedSpans(before: string, after: string): [Span, Span] | null {
  const a = before.match(WORD) ?? [];
  const b = after.match(WORD) ?? [];
  const most = Math.min(a.length, b.length);
  let head = 0;
  while (head < most && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < most - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  const lengthOf = (words: string[]) => words.join("").length;
  const start = lengthOf(a.slice(0, head));
  const same = start + lengthOf(a.slice(a.length - tail));
  const shared = a.slice(0, head).concat(a.slice(a.length - tail)).join("").trim().length;
  if (shared * 3 < Math.min(before.trim().length, after.trim().length)) return null;
  return [
    [start, before.length - (same - start)],
    [start, after.length - (same - start)],
  ];
}

/** The changed words of each line of a hunk, by its place in the hunk. */
export function spansOf(lines: DiffLine[]): Map<number, Span> {
  const spans = new Map<number, Span>();
  let at = 0;
  while (at < lines.length) {
    if (lines[at].line_type !== "Removed") {
      at++;
      continue;
    }
    const removed = at;
    while (lines[at]?.line_type === "Removed") at++;
    const added = at;
    while (lines[at]?.line_type === "Added") at++;
    // The first old line became the first new one, and so on.
    for (let i = 0; i < Math.min(added - removed, at - added); i++) {
      const pair = changedSpans(lines[removed + i].content, lines[added + i].content);
      if (!pair) continue;
      if (pair[0][0] < pair[0][1]) spans.set(removed + i, pair[0]);
      if (pair[1][0] < pair[1][1]) spans.set(added + i, pair[1]);
    }
  }
  return spans;
}

/** Puts `<mark>` around some letters of a line that has its colors already. */
export function markHtml(html: string, [start, end]: Span): string {
  let at = 0;
  let out = "";
  let marked = false;
  for (const [piece] of html.matchAll(/<[^>]*>|&[^;\s]+;|[^<&]|[<&]/gu)) {
    const isTag = piece.length > 1 && piece[0] === "<";
    const wanted = at >= start && at < end;
    if (marked && (isTag || !wanted)) {
      out += "</mark>";
      marked = false;
    }
    if (!isTag && wanted && !marked) {
      out += "<mark>";
      marked = true;
    }
    out += piece;
    if (!isTag) at += piece[0] === "&" && piece.length > 1 ? 1 : piece.length;
  }
  return marked ? `${out}</mark>` : out;
}

export interface SideBySideRow {
  left: ShownLine | null;
  right: ShownLine | null;
  leftSpan?: Span;
  rightSpan?: Span;
}

/** Pairs the lines of a hunk: removed ones beside those that took their
 *  place, unchanged ones on both sides. */
export function sideBySide(lines: ShownLine[], spans: ReadonlyMap<number, Span>): SideBySideRow[] {
  const rows: SideBySideRow[] = [];
  let removed: number[] = [];
  const flush = () => {
    for (const i of removed) rows.push({ left: lines[i], right: null, leftSpan: spans.get(i) });
    removed = [];
  };
  lines.forEach((line, i) => {
    if (line.line_type === "Removed") {
      removed.push(i);
    } else if (line.line_type === "Added") {
      const opposite = removed.shift();
      rows.push({
        left: opposite === undefined ? null : lines[opposite],
        right: line,
        leftSpan: opposite === undefined ? undefined : spans.get(opposite),
        rightSpan: spans.get(i),
      });
    } else {
      flush();
      rows.push({ left: line, right: line });
    }
  });
  flush();
  return rows;
}
