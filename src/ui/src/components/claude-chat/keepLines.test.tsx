import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { MessageMarkdown } from "../chat/MessageMarkdown";
import { keepingLines } from "./keepLines";

const step = keepingLines(null);
const html = (content: string) =>
  renderToStaticMarkup(<MessageMarkdown content={content} rehypePlugin={step} />);

describe("keepLines", () => {
  it("keeps the lines that Claude wrote", () => {
    expect(html("1\n2\n3")).toContain("<p>1<br/>2<br/>3</p>");
    expect(html("- one\n  **two**\n  - three")).toContain("one<br/><strong>two</strong><ul>");
    expect(html("**a**\n**b**")).toContain("<strong>a</strong><br/><strong>b</strong>");
  });

  it("breaks a line once, also where Markdown breaks it already", () => {
    expect(html("one  \ntwo")).toContain("<p>one<br/>two</p>");
  });

  it("leaves code and the space between blocks alone", () => {
    expect(html("```\na\nb\n```")).not.toContain("<br");
    expect(html("- a\n  - b\n- c\n\ntext\n\ntext")).not.toContain("<br");
    expect(html("| a | b |\n|---|---|\n| 1 | 2 |")).not.toContain("<br");
  });

  it("is the same step for the same step", () => {
    const other = () => () => {};
    expect(keepingLines(other)).toBe(keepingLines(other));
    expect(keepingLines(null)).toBe(step);
  });
});
