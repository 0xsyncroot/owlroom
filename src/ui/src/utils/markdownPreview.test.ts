import { describe, expect, it } from "vitest";
import { clippedMarkdownPreview, markdownPreview } from "./markdownPreview";

describe("markdownPreview", () => {
  it("leaves tables out of the prose around them", () => {
    const md =
      "Done. All rules are kept.\n\n| Rule | Before | After |\n| --- | --- | --- |\n| Postcode | `A` | `B` |\n\nNothing else moved.";
    expect(markdownPreview(md)).toBe("Done. All rules are kept. Nothing else moved.");
  });

  it("recognises tables without outer pipes and headers still waiting for their rule", () => {
    expect(markdownPreview("Before\n\na | b\n--- | ---\n1 | 2\n\nAfter")).toBe("Before After");
    expect(markdownPreview("Streaming\n\n| Rule | Before |")).toBe("Streaming");
  });

  it("keeps a sentence that only happens to use a pipe", () => {
    expect(markdownPreview("Run `a | b` or use x | y here.")).toBe("Run a | b or use x | y here.");
  });

  it("drops fences, closed or still streaming", () => {
    expect(markdownPreview("Moved it:\n```ts\nconst a = 1;\n```\nTests pass.")).toBe(
      "Moved it: Tests pass.",
    );
    expect(markdownPreview("Here goes\n```ts\nconst a")).toBe("Here goes");
  });

  it("strips headings, quotes, lists, tasks and rules", () => {
    expect(
      markdownPreview("## Next\n\n1. Run the suite\n- [x] Remove it\n\n---\n\n> The coupon is untouched."),
    ).toBe("Next: 1. Run the suite Remove it The coupon is untouched.");
    expect(markdownPreview("# Migrate the settings table.\n\nAdd the column.")).toBe(
      "Migrate the settings table. Add the column.",
    );
    expect(markdownPreview("Plan\n\n## Steps")).toBe("Plan Steps");
  });

  it("strips inline marks but keeps identifiers whole", () => {
    expect(markdownPreview("**Bold**, *it*, ~~old~~, __b__ and _i_")).toBe("Bold, it, old, b and i");
    expect(markdownPreview("Set `max_len_px` and user_first_name, 2 * 3 * 4")).toBe(
      "Set max_len_px and user_first_name, 2 * 3 * 4",
    );
    expect(markdownPreview("`**kwargs**` see [the docs](https://x.dev/a) ![shot](a.png)")).toBe(
      "**kwargs** see the docs shot",
    );
  });

  it("falls back to the words of a table or code when there is nothing else", () => {
    expect(markdownPreview("| Rule | Now |\n|---|---|\n| Postcode | ok |")).toBe("Rule, Now Postcode, ok");
    expect(markdownPreview("```\nbun test\n```")).toBe("bun test");
    expect(markdownPreview("  \n")).toBe("");
  });

  it("clips long text with one ellipsis", () => {
    expect(clippedMarkdownPreview("one two three", 8)).toBe("one two…");
    expect(clippedMarkdownPreview("short", 8)).toBe("short");
  });
});
