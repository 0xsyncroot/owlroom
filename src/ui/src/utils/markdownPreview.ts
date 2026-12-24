/**
 * Plain prose for a short preview of a chat message (dashboard and project
 * cards). Tables, code fences and rules say nothing once squeezed into a
 * line or two, so they are left out; every other block keeps its words and
 * loses its marks. A message that is only a table or only code falls back
 * to those words, so a card never claims there is no message.
 */
export function markdownPreview(source: string): string {
  const { prose, tables, code } = splitBlocks(source);
  return (
    joinLines(prose.map(plainLine)) ||
    joinLines(tables.map(tableRowText)) ||
    joinLines(code)
  );
}

/** `markdownPreview`, cut at `max` characters with an ellipsis. */
export function clippedMarkdownPreview(source: string, max = 160): string {
  const text = markdownPreview(source);
  return text.length > max ? `${text.slice(0, max).trimEnd()}…` : text;
}

const FENCE = /^\s{0,3}(`{3,}|~{3,})/;
// `| --- | :-: |`, with or without the outer pipes; one column needs a pipe.
const TABLE_RULE = /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/;
const HORIZONTAL_RULE = /^\s{0,3}([-*_=])(\s*\1){2,}\s*$/;

function splitBlocks(source: string): { prose: string[]; tables: string[]; code: string[] } {
  const prose: string[] = [];
  const tables: string[] = [];
  const code: string[] = [];
  const lines = source.replace(/<!--[\s\S]*?-->/g, " ").split(/\r?\n/);

  let fence: string | null = null;
  let inTable = false;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const mark = FENCE.exec(line)?.[1];
    if (fence !== null) {
      // A message still streaming may never close its fence.
      if (mark && mark[0] === fence[0] && mark.length >= fence.length) fence = null;
      else code.push(line);
      continue;
    }
    if (mark) {
      fence = mark;
      inTable = false;
      continue;
    }
    if (inTable && line.includes("|")) {
      if (!TABLE_RULE.test(line)) tables.push(line);
      continue;
    }
    const next = lines[i + 1] ?? "";
    inTable =
      line.includes("|") &&
      // A header over its rule, or a header row whose rule has not arrived.
      ((next.includes("|") && TABLE_RULE.test(next)) || /^\s*\|.*\|\s*$/.test(line));
    if (inTable) {
      tables.push(line);
      continue;
    }
    if (HORIZONTAL_RULE.test(line)) continue;
    prose.push(line);
  }
  return { prose, tables, code };
}

function plainLine(line: string): string {
  let text = line.replace(/^\s*(?:>\s?)+/, "");
  const heading = /^\s{0,3}#{1,6}(?:\s+|$)(.*?)\s*#*\s*$/.exec(text);
  if (heading) text = heading[1];
  text = text.replace(/^\s*[-*+]\s+(?:\[[ xX]\]\s+)?/, "");
  text = inlineText(text).trim();
  // Headings run into the next line once joined; a colon keeps them apart.
  return heading && /[\p{L}\p{N})]$/u.test(text) ? `${text}:` : text;
}

function tableRowText(row: string): string {
  return row
    .split("|")
    .map((cell) => inlineText(cell).trim())
    .filter(Boolean)
    .join(", ");
}

function inlineText(text: string): string {
  // Code spans hold literal text: set them aside so their `*` and `_`
  // survive the emphasis rules.
  const spans: string[] = [];
  return text
    .replace(/(`+)(.+?)\1/g, (_, _ticks: string, body: string) => {
      spans.push(body.trim());
      return `\u0000${spans.length - 1}\u0000`;
    })
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/<\/?[a-zA-Z][^>]*>/g, "")
    .replace(/(\*{1,3}|~~)(?=\S)(.+?)(?<=\S)\1/g, "$2")
    // Underscores only at word edges, so snake_case names stay whole.
    .replace(/(?<![\p{L}\p{N}_])(_{1,3})(?=\S)(.+?)(?<=\S)\1(?![\p{L}\p{N}_])/gu, "$2")
    // eslint-disable-next-line no-control-regex -- the placeholder set above
    .replace(/\u0000(\d+)\u0000/g, (_, i: string) => spans[Number(i)]);
}

function joinLines(lines: string[]): string {
  // A dangling heading ("Next:") at the end has nothing left to introduce.
  return lines.join(" ").replace(/\s+/g, " ").trim().replace(/:$/, "");
}
