import type { Element, ElementContent, Root } from "hast";

type Step = () => (tree: Root) => void;

const LEFT_ALONE = new Set(["code", "pre", "script", "style"]);
const IN_A_LINE = new Set(["a", "code", "del", "em", "img", "input", "span", "strong"]);

const inALine = (node: ElementContent | Root["children"][number] | undefined) =>
  node?.type === "element" && IN_A_LINE.has(node.tagName);

/** A line that Claude ends is a line here too, like in the terminal. Markdown
 *  alone would join the lines of a paragraph. */
export function keepLines(tree: Root): void {
  const walk = (node: Root | Element, inText: boolean) => {
    for (let i = 0; i < node.children.length; i++) {
      const child = node.children[i];
      if (child.type === "element" && !LEFT_ALONE.has(child.tagName)) {
        walk(child, inText || child.tagName === "p");
      }
      if (child.type !== "text" || !child.value.includes("\n")) continue;
      // Beside a block, as in a list item, a line break is only layout.
      const before = node.children[i - 1];
      const inside = inText || inALine(before) || inALine(node.children[i + 1]);
      if (!inside && !child.value.trim()) continue;
      const broken = before?.type === "element" && before.tagName === "br";
      let text = child.value;
      if (broken || (!inText && !inALine(before))) text = text.replace(/^\n/, "");
      if (!inText && !inALine(node.children[i + 1])) text = text.replace(/\n$/, "");
      const lines = text.split("\n");
      const drawn = lines.flatMap((line, n): ElementContent[] => [
        ...(n ? [{ type: "element", tagName: "br", properties: {}, children: [] } as Element] : []),
        ...(line ? [{ type: "text", value: line } as const] : []),
      ]);
      node.children.splice(i, 1, ...drawn);
      i += drawn.length - 1;
    }
  };
  walk(tree, false);
}

const alone: Step = () => keepLines;
const withStep = new WeakMap<Step, Step>();

/** `step`, and the lines kept. The same one for the same step. */
export function keepingLines(step: Step | null): Step {
  if (!step) return alone;
  let both = withStep.get(step);
  if (!both) {
    both = () => {
      const run = step();
      return (tree) => {
        run(tree);
        keepLines(tree);
      };
    };
    withStep.set(step, both);
  }
  return both;
}
