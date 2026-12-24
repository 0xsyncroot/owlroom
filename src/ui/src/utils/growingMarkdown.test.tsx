import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import "../i18n";
import { MessageMarkdown } from "../components/chat/MessageMarkdown";
import { growingParts } from "./growingMarkdown";

/** Line ends between two elements show nothing. */
const html = (text: string, growing: boolean) =>
  renderToStaticMarkup(<MessageMarkdown content={text} growing={growing} />).replace(/>\n+</g, "><");

const ANSWER = `Two causes, see \`src/a.ts\`.

## First
A line
and its second line.

- one

  more of one
- two

1. first

2. second

\`\`\`ts
const a = 1;

- not a list
\`\`\`

| a | b |
| - | - |
| 1 | 2 |

> quote

> another

    four spaces, code

Setext
======

***

The end, with **bold** and \`<b>\` in code.
`;

describe("growingParts", () => {
  it("loses nothing", () => {
    expect(growingParts(ANSWER).join("\n")).toBe(ANSWER);
    expect(growingParts("")).toEqual([""]);
  });

  it("cuts between blocks, not inside code or a list", () => {
    expect(growingParts("a\n\nb\n\n- x\n\n- y\n\n```\n1\n\n2\n```\n\nc").map((p) => p.trim())).toEqual([
      "a",
      "b\n\n- x\n\n- y",
      "```\n1\n\n2\n```",
      "c",
    ]);
  });

  it("changes only its last part while text is added", () => {
    let before = growingParts("");
    for (let end = 1; end <= ANSWER.length; end++) {
      const now = growingParts(ANSWER.slice(0, end));
      expect(now.slice(0, before.length - 1)).toEqual(before.slice(0, -1));
      before = now;
    }
  });

  it.each([
    ["a definition of a link", "See [it][1].\n\nMore.\n\n[1]: https://example.com"],
    ["a footnote", "A[^1]\n\nB\n\n[^1]: note"],
    ["HTML around several blocks", "<details>\n\nA\n\n</details>\n\nB"],
    ["colours of a terminal", "\x1b[31mred\n\nstill red\x1b[0m"],
  ])("leaves %s in one piece", (_, text) => {
    expect(growingParts(text)).toEqual([text]);
  });
});

it("looks the same in parts as in one piece, at every point", () => {
  for (let end = 0; end <= ANSWER.length; end += 7) {
    const text = ANSWER.slice(0, end);
    expect(html(text, true)).toBe(html(text, false));
  }
  expect(html(ANSWER, true)).toBe(html(ANSWER, false));
});
