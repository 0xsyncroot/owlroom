// Text that is being written grows at its end. What is before the last block
// doesn't change any more, so only that one has to be read again.

const FENCE = /^\s*(`{3,}|~{3,})/;
/** Goes on with the block before it, also after an empty line. A number may
 *  become the next point of a list. */
const GOES_ON = /^(\s|[-*+](\s|$)|\d{1,9}([.)](\s|$)|$))/;
/** These change or enclose what is elsewhere in the text: escape codes,
 *  definitions of links, footnotes, the rules around a callout. */
// eslint-disable-next-line no-control-regex
const REACHES_FAR = /\x1b|^ {0,3}\[[^\]]+\]:|\[\^|─{3}/m;
const TAG = /<[a-z!/?]/i;

/** Cut markdown where a cut changes nothing in how it looks. Only the last
 *  part changes while text is added at the end. */
export function growingParts(text: string): string[] {
  if (REACHES_FAR.test(text)) return [text];
  const parts: string[] = [];
  const lines = text.split("\n");
  let from = 0;
  let fence: string | null = null;
  for (const [i, line] of lines.entries()) {
    const mark = FENCE.exec(line)?.[1];
    if (fence !== null) {
      if (mark?.startsWith(fence) && line.trim() === mark) fence = null;
      continue;
    }
    // Code in the line that is being written may still be open.
    const code = i === lines.length - 1 ? /`[^`]*(`|$)/g : /`[^`]*`/g;
    if (TAG.test(line.replace(code, ""))) return [text];
    if (i > from && lines[i - 1].trim() === "" && line !== "" && !GOES_ON.test(line)) {
      parts.push(lines.slice(from, i).join("\n"));
      from = i;
    }
    if (mark) fence = mark;
  }
  parts.push(lines.slice(from).join("\n"));
  return parts;
}
