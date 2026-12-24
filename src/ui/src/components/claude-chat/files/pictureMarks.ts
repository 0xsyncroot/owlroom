import type { Element, ElementContent, Root } from "hast";
import type { ClaudeChatEntry, ClaudePromptFile } from "../../../types/claudeChat";

/** A picture that the text of a conversation can name as `[Image #3]`. */
export interface MarkedPicture {
  number: number;
  entryId: string;
  file: ClaudePromptFile;
}

/** The pictures of a conversation that have a number. One that two of them
 *  have names neither: better no link than the wrong picture. */
export function markedPictures(entries: ClaudeChatEntry[]): MarkedPicture[] {
  const byNumber = new Map<number, MarkedPicture | null>();
  for (const entry of entries) {
    if (entry.kind !== "prompt") continue;
    for (const file of entry.files ?? []) {
      if (file.kind !== "image" || file.number == null) continue;
      const { number } = file;
      byNumber.set(number, byNumber.has(number) ? null : { number, entryId: entry.id, file });
    }
  }
  return [...byNumber.values()].filter((picture) => picture !== null);
}

/** `text` cut at the marks of `numbers`: words, and the numbers of marks. */
export function cutAtMarks(text: string, numbers: ReadonlySet<number>): (string | number)[] {
  const parts: (string | number)[] = [];
  let from = 0;
  for (const mark of text.matchAll(/\[Image #(\d+)\]/g)) {
    const number = Number(mark[1]);
    if (!numbers.has(number)) continue;
    if (mark.index > from) parts.push(text.slice(from, mark.index));
    parts.push(number);
    from = mark.index + mark[0].length;
  }
  if (from < text.length) parts.push(text.slice(from));
  return parts;
}

const LEFT_ALONE = new Set(["code", "pre", "a", "script", "style"]);

/** The same in Markdown: a rehype step that makes the marks clickable. */
export function markPictures(tree: Root, numbers: ReadonlySet<number>, className: string): void {
  const walk = (node: Root | Element) => {
    for (let i = 0; i < node.children.length; i++) {
      const child = node.children[i];
      if (child.type === "element" && !LEFT_ALONE.has(child.tagName)) walk(child);
      if (child.type !== "text") continue;
      const parts = cutAtMarks(child.value, numbers);
      if (!parts.some((part) => typeof part === "number")) continue;
      const drawn = parts.map(
        (part): ElementContent =>
          typeof part === "string"
            ? { type: "text", value: part }
            : {
                type: "element",
                tagName: "span",
                properties: { className: [className], role: "button", tabIndex: 0, dataPictureMark: String(part) },
                children: [{ type: "text", value: `[Image #${part}]` }],
              },
      );
      node.children.splice(i, 1, ...drawn);
      i += drawn.length - 1;
    }
  };
  walk(tree);
}
