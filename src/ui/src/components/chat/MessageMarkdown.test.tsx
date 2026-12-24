import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { MessageMarkdown } from "./MessageMarkdown";

const list = (count: number, first = 1) =>
  renderToStaticMarkup(
    <MessageMarkdown
      content={Array.from({ length: count }, (_, i) => `${first + i}. item`).join("\n")}
    />,
  );

it.each([
  [9, 1, 2],
  [10, 1, 2],
  [100, 1, 3],
  [3, 98, 3],
])("makes room for the widest number of %i items from %i", (count, first, digits) => {
  expect(list(count, first)).toContain(`--ol-digits:${digits}`);
});

it("numbers on from where the text starts", () => {
  expect(list(2, 5)).toContain("--ol-before:4");
});
