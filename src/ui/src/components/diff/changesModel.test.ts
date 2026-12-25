import { describe, expect, it } from "vitest";
import type { DiffHunk, DiffLine } from "../../types/diff";
import {
  changedSpans,
  changesIn,
  gapAfter,
  gapsBefore,
  isNew,
  markHtml,
  placeOf,
  rangeOf,
  sideBySide,
  spansOf,
  type ChangeLists,
} from "./changesModel";

const line = (
  line_type: DiffLine["line_type"],
  content: string,
  old_line_number: number | null,
  new_line_number: number | null,
): DiffLine => ({ line_type, content, old_line_number, new_line_number });

describe("which changes show", () => {
  const file = (path: string) => ({ path, status: "Modified" as const });
  const lists: ChangeLists = {
    files: [file("a"), file("b")],
    staged: {
      committed: [file("a")],
      staged: [file("s")],
      unstaged: [file("s"), file("u")],
      untracked: [file("n")],
    },
    commits: [
      {
        hash: "abc",
        short_hash: "ab",
        subject: "one",
        author: "x",
        date: "2026-01-01",
        files: [file("c")],
      },
    ],
  };
  const shown = (range: Parameters<typeof changesIn>[0], commit: string | null = null) =>
    changesIn(range, lists, commit).map(({ file, layer, commit }) => [file.path, layer, commit]);

  it("follows what was clicked", () => {
    expect(rangeOf(null, null)).toBe("all");
    expect(rangeOf("staged", null)).toBe("uncommitted");
    expect(rangeOf("untracked", null)).toBe("uncommitted");
    expect(rangeOf("committed", null)).toBe("committed");
    expect(rangeOf("committed", "abc")).toBe("commit");
  });

  it("takes each file with what it is compared with", () => {
    expect(shown("all")).toEqual([["a", null, null], ["b", null, null]]);
    // Staged and changed again since: both.
    expect(shown("uncommitted")).toEqual([
      ["s", "staged", null],
      ["s", "unstaged", null],
      ["u", "unstaged", null],
      ["n", "untracked", null],
    ]);
    expect(shown("committed")).toEqual([["a", "committed", null]]);
    expect(shown("commit", "abc")).toEqual([["c", "committed", "abc"]]);
    expect(shown("commit", "gone")).toEqual([]);
  });

  it("knows a new file", () => {
    const change = { file: file("n"), layer: null, commit: null };
    expect(isNew(change)).toBe(false);
    expect(isNew({ ...change, layer: "untracked" })).toBe(true);
    expect(isNew({ ...change, file: { path: "n", status: "Added" } })).toBe(true);
  });
});

describe("the lines around the changes", () => {
  const hunks: DiffHunk[] = [
    {
      old_start: 10,
      new_start: 10,
      header: "@@ -10,3 +10,4 @@ fn main() {",
      lines: [
        line("Context", "a", 10, 10),
        line("Added", "b", null, 11),
        line("Added", "c", null, 12),
        line("Context", "d", 11, 13),
      ],
    },
    {
      old_start: 40,
      new_start: 42,
      header: "@@ -40,2 +42,1 @@",
      lines: [line("Removed", "e", 40, null), line("Context", "f", 41, 42)],
    },
  ];

  it("counts what is left out before each, and after the last", () => {
    expect(gapsBefore(hunks)).toEqual([
      { from: 1, count: 9, toOld: 0 },
      { from: 14, count: 28, toOld: -2 },
    ]);
    expect(gapAfter(hunks, 50)).toEqual({ from: 43, count: 8, toOld: -1 });
    expect(gapAfter(hunks, 42).count).toBe(0);
  });

  it("puts a hunk with only removed lines after the line it names", () => {
    const removed: DiffHunk = {
      old_start: 5,
      new_start: 4,
      header: "@@ -5,1 +4,0 @@",
      lines: [line("Removed", "x", 5, null)],
    };
    expect(gapsBefore([removed])[0]).toEqual({ from: 1, count: 4, toOld: 0 });
    // The next unchanged line is 5, which was 6.
    expect(gapAfter([removed], 9)).toEqual({ from: 5, count: 5, toOld: 1 });
  });

  it("names the place git found", () => {
    expect(placeOf(hunks[0].header)).toBe("fn main() {");
    expect(placeOf(hunks[1].header)).toBe("");
  });
});

describe("changed words", () => {
  const words = (before: string, after: string) => {
    const spans = changedSpans(before, after);
    return spans && [before.slice(...spans[0]), after.slice(...spans[1])];
  };

  it("marks whole words", () => {
    expect(words("const width = 10;", "const height = 10;")).toEqual(["width", "height"]);
    expect(words("call(a)", "call(a, b)")).toEqual(["", ", b"]);
    expect(words("tên người dùng", "tên người mới")).toEqual(["dùng", "mới"]);
  });

  it("counts a letter that stands on both sides once", () => {
    expect(words("aa aa", "aa aa aa")).toEqual(["", " aa"]);
  });

  it("marks nothing when the lines have little in common", () => {
    expect(words("import x from 'y';", "return total + 1;")).toBeNull();
  });

  it("pairs old and new lines from the top", () => {
    const pair = [line("Removed", "let a = 1;", 1, null), line("Added", "let a = 2;", null, 1)];
    expect([...spansOf(pair)]).toEqual([[0, [8, 9]], [1, [8, 9]]]);
    // More lines follow, new ones.
    expect(spansOf([...pair, line("Added", "let a = 3;", null, 2)]).size).toBe(2);
    expect(spansOf([line("Context", "x", 1, 1), ...pair]).has(1)).toBe(true);
    expect(spansOf([pair[0]]).size).toBe(0);
  });

  it("marks through colors and escaped letters", () => {
    const html = '<span style="color:red">a &lt; b</span><span>c</span>';
    expect(markHtml(html, [2, 6])).toBe(
      '<span style="color:red">a <mark>&lt; b</mark></span><span><mark>c</mark></span>',
    );
    expect(markHtml("a &amp; b", [4, 5])).toBe("a &amp; <mark>b</mark>");
    expect(markHtml("😀 b", [3, 4])).toBe("😀 <mark>b</mark>");
  });
});

it("puts a removed line beside the one that took its place", () => {
  const [same, old1, old2, new1, end] = [
    line("Context", "s", 1, 1),
    line("Removed", "o1", 2, null),
    line("Removed", "o2", 3, null),
    line("Added", "n1", null, 2),
    line("Context", "e", 4, 3),
  ];
  const rows = sideBySide([same, old1, old2, new1, end], new Map());
  expect(rows.map(({ left, right }) => [left?.content, right?.content])).toEqual([
    ["s", "s"],
    ["o1", "n1"],
    ["o2", undefined],
    ["e", "e"],
  ]);
});
