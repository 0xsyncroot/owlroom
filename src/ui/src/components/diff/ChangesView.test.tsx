// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import type { FileDiff } from "../../types/diff";
import type { Workspace } from "../../types/workspace";
import { ChangesView } from "./ChangesView";

// As in the app's window. React looks for it when it is loaded, and then compares
// the properties of all that it draws again.
vi.hoisted(() => {
  console.timeStamp ??= () => {};
});
const mocks = vi.hoisted(() => ({
  loadFileDiff: vi.fn(),
  loadCommitFileDiff: vi.fn(),
  read: vi.fn(),
}));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, with_?: Record<string, unknown>) =>
      with_ ? `${key} ${Object.values(with_).join(" ")}` : key,
  }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));
vi.mock("../../services/tauri", async (original) => ({
  ...(await original<typeof import("../../services/tauri")>()),
  loadFileDiff: mocks.loadFileDiff,
  loadCommitFileDiff: mocks.loadCommitFileDiff,
  readWorkspaceFileForViewer: mocks.read,
}));
vi.mock("../../utils/highlight", () => ({
  getCachedHighlight: () => null,
  highlightCode: async () => null,
}));
vi.mock("../../utils/grammarRegistry", () => ({
  bootstrapGrammarRegistry: async () => {},
  getRegisteredPluginLanguages: () => [],
}));
vi.mock("../chat/MessageMarkdown", () => ({
  MessageMarkdown: ({ content }: { content: string }) => <article>{content}</article>,
}));

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean })
  .IS_REACT_ACT_ENVIRONMENT = true;

/** Files say themselves when they come near. */
let come: (path: string) => Promise<void>;
class Near {
  static all: Near[] = [];
  seen: Element[] = [];
  tell: IntersectionObserverCallback;
  constructor(tell: IntersectionObserverCallback) {
    this.tell = tell;
    Near.all.push(this);
  }
  observe(element: Element) {
    this.seen.push(element);
  }
  unobserve(element: Element) {
    this.seen = this.seen.filter((el) => el !== element);
  }
  disconnect() {
    this.seen = [];
  }
  /** What it stands for is near what is seen now, or far from it. */
  say(target: Element | undefined, isIntersecting: boolean, height = 500) {
    if (!target) return;
    const entry = { target, isIntersecting, boundingClientRect: { height } };
    this.tell([entry as unknown as IntersectionObserverEntry], this as unknown as IntersectionObserver);
  }
  fileOf(path: string) {
    return this.seen.find((el) =>
      (el as HTMLElement).dataset.changeKey?.startsWith(`${path}\n`),
    );
  }
}
const goes = (target: () => Element | undefined, isNear: boolean, height?: number) =>
  act(async () => Near.all.at(-1)?.say(target(), isNear, height));
const leave = (path: string, height?: number) =>
  goes(() => Near.all.at(-1)?.fileOf(path), false, height);

// Another one each time: what was shown of a workspace is kept.
let WS = "";
let made = 0;
let root: Root;
let container: HTMLElement;

const diffOf = (path: string, word: string): FileDiff => ({
  path,
  is_binary: false,
  hunks: [
    {
      old_start: 5,
      new_start: 5,
      header: "@@ -5,2 +5,2 @@ function top() {",
      lines: [
        { line_type: "Context", content: "same", old_line_number: 5, new_line_number: 5 },
        { line_type: "Removed", content: "let a = old;", old_line_number: 6, new_line_number: null },
        { line_type: "Added", content: `let a = ${word};`, old_line_number: null, new_line_number: 6 },
      ],
    },
  ],
});
const cards = () => [...container.querySelectorAll<HTMLElement>("section")];
const card = (name: string) => cards().find((el) => el.textContent?.includes(name))!;
const button = (within: Element, name: string) =>
  [...within.querySelectorAll("button")].find(
    (b) => b.getAttribute("aria-label") === name || b.textContent?.includes(name),
  )!;
const press = (el: Element) =>
  act(async () => {
    el.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
const rows = (within: Element) =>
  [...within.querySelectorAll("code")]
    .map((code) => code.parentElement!)
    .filter((row) => row.tagName === "DIV")
    .map((row) => [row.dataset.change ?? "same", row.textContent]);

beforeEach(() => {
  Near.all = [];
  vi.stubGlobal("IntersectionObserver", Near);
  come = (path) => goes(() => Near.all.at(-1)?.fileOf(path), true);
  WS = `w${++made}`;
  mocks.loadFileDiff.mockReset().mockImplementation(async (_f, _b, path: string) => diffOf(path, "next"));
  mocks.loadCommitFileDiff.mockReset().mockImplementation(async (_f, _h, path: string) => diffOf(path, "then"));
  mocks.read.mockReset().mockResolvedValue({
    content: "1\n2\n3\n4\nsame\nlet a = next;\n7\n8\n",
    is_binary: false,
    truncated: false,
    size_bytes: 40,
  });
  useAppStore.setState({
    workspaces: [{ id: WS, repository_id: "r1", worktree_path: "/work" } as Workspace],
    selectedWorkspaceId: WS,
    defaultBranches: { r1: "origin/main" },
    diffFiles: [
      { path: "src/a.ts", status: "Modified", additions: 1, deletions: 1 },
      { path: "docs/b.md", status: "Added", additions: 2, deletions: 0 },
      { path: "gone.ts", status: "Deleted", additions: 0, deletions: 9 },
    ],
    diffStagedFiles: {
      committed: [],
      staged: [],
      unstaged: [{ path: "src/a.ts", status: "Modified", additions: 1, deletions: 1 }],
      untracked: [{ path: "docs/b.md", status: "Added", additions: 2, deletions: 0 }],
    },
    commitHistory: null,
    diffMergeBase: "base",
    diffLoading: false,
    diffViewMode: "Unified",
    diffSelectedFile: "src/a.ts",
    diffSelectedLayer: null,
    diffSelectedCommitHash: null,
    diffTabsByWorkspace: {},
  });
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

const show = () => act(async () => root.render(<ChangesView workspaceId={WS} />));

describe("ChangesView", () => {
  it("lists all changed files, and reads the lines of those that come near", async () => {
    await show();
    expect(cards().map((el) => el.querySelector("header")!.textContent)).toEqual([
      "a.tssrc+1−1",
      "b.mddocschanges_new+2",
      "gone.tschanges_deleted−9",
    ]);
    expect(button(container, "changes_since main")).toBeTruthy();
    expect(mocks.loadFileDiff).not.toHaveBeenCalled();

    await come("src/a.ts");
    expect(mocks.loadFileDiff.mock.calls).toEqual([["/work", "base", "src/a.ts", undefined, WS]]);
    const own = card("a.ts");
    expect(rows(own)).toEqual([
      ["same", "55same"],
      ["removed", "6let a = old;"],
      ["added", "6let a = next;"],
    ]);
    expect([...own.querySelectorAll("mark")].map((mark) => mark.textContent)).toEqual(["old", "next"]);
    expect(own.textContent).toContain("changes_unmodified 4function top() {");
  });

  it("shows a new file without colors", async () => {
    await show();
    await come("docs/b.md");
    expect(rows(card("b.md")).every(([change]) => change === "same")).toBe(true);
    expect(card("b.md").querySelector("mark")).toBeNull();
  });

  it("leaves a deleted file closed until somebody opens it", async () => {
    await show();
    await come("gone.ts");
    expect(mocks.loadFileDiff).not.toHaveBeenCalled();
    await press(button(card("gone.ts"), "gone.ts"));
    expect(mocks.loadFileDiff).toHaveBeenCalledTimes(1);
    expect(button(card("gone.ts"), "changes_open_file")).toBeUndefined();
  });

  it("shows the unchanged lines around a change from the file itself", async () => {
    await show();
    await come("src/a.ts");
    const own = card("a.ts");
    await press(button(own, "changes_unmodified"));
    expect(rows(own).slice(0, 4).map(([, text]) => text)).toEqual(["111", "222", "333", "444"]);
    await press(button(own, "changes_more_lines"));
    expect(rows(own).slice(-2).map(([, text]) => text)).toEqual(["777", "888"]);
    expect(button(own, "changes_more_lines")).toBeUndefined();
  });

  it("reads again with a new list, keeping what is shown until then", async () => {
    await show();
    await come("src/a.ts");
    let finish: (diff: FileDiff) => void = () => {};
    mocks.loadFileDiff.mockImplementation(() => new Promise((done) => (finish = done)));
    await act(async () => useAppStore.setState({ diffFiles: [...useAppStore.getState().diffFiles] }));
    expect(mocks.loadFileDiff).toHaveBeenCalledTimes(2);
    expect(card("a.ts").textContent).toContain("let a = next;");
    await act(async () => finish(diffOf("src/a.ts", "newest")));
    expect(card("a.ts").textContent).toContain("let a = newest;");
  });

  it("keeps the files while git looks again", async () => {
    await show();
    await come("src/a.ts");
    await act(async () =>
      useAppStore.setState({ diffFiles: [], diffMergeBase: null, diffLoading: true }),
    );
    expect(cards()).toHaveLength(3);
    expect(card("a.ts").textContent).toContain("let a = next;");
    await act(async () => useAppStore.setState({ diffLoading: false }));
    expect(container.textContent).toContain("diff_no_changes");
  });

  it("goes to other changes from the menu", async () => {
    await show();
    await press(button(container, "changes_since main"));
    await press(button(document.body.querySelector("[role=menu]")!, "rail_changes_uncommitted"));
    expect(useAppStore.getState().diffSelectedLayer).toBe("unstaged");
    expect(cards()).toHaveLength(2);
    await come("src/a.ts");
    expect(mocks.loadFileDiff.mock.calls.at(-1)).toEqual(["/work", "base", "src/a.ts", "unstaged", WS]);
  });

  it("shows one commit against the one before it", async () => {
    const commit = {
      hash: "abcdef123",
      short_hash: "abcdef1",
      subject: "x",
      author: "y",
      date: "2026-01-01T00:00:00Z",
      files: [{ path: "src/a.ts", status: "Modified" as const }],
    };
    useAppStore.setState({
      commitHistory: [commit],
      diffSelectedLayer: "committed",
      diffSelectedCommitHash: commit.hash,
    });
    await show();
    await come("src/a.ts");
    expect(button(container, "changes_commit abcdef1")).toBeTruthy();
    expect(mocks.loadCommitFileDiff).toHaveBeenCalledWith("/work", "abcdef123", "src/a.ts", WS);
    expect(button(card("a.ts"), "changes_unmodified").disabled).toBe(true);
  });

  it("puts old and new beside each other", async () => {
    useAppStore.setState({ diffViewMode: "SideBySide" });
    await show();
    await come("src/a.ts");
    expect(rows(card("a.ts")).map(([change]) => change)).toEqual([
      "same", "same", "removed", "added",
    ]);
  });

  it("asks before it shows very many lines", async () => {
    useAppStore.setState({
      diffFiles: [{ path: "big.lock", status: "Modified", additions: 9000, deletions: 1 }],
    });
    await show();
    await come("big.lock");
    expect(mocks.loadFileDiff).not.toHaveBeenCalled();
    await press(button(card("big.lock"), "changes_show_many 9001"));
    expect(mocks.loadFileDiff).toHaveBeenCalledTimes(1);
  });

  it("shows a Markdown file as it looks, and opens a file beside the chat", async () => {
    await show();
    await press(button(card("b.md"), "diff_tooltip_preview"));
    expect(card("b.md").querySelector("article")?.textContent).toContain("let a = next;");
    await press(button(card("b.md"), "changes_open_file"));
    expect(useAppStore.getState().activeFileTabByWorkspace[WS]).toBe("docs/b.md");
  });

  it("says why the lines could not be read", async () => {
    mocks.loadFileDiff.mockRejectedValue("no such commit");
    await show();
    await come("src/a.ts");
    expect(card("a.ts").textContent).toContain("diff_preview_failed no such commit");
  });

  /** A new file with so many lines, which git doesn't count. */
  const newFile = (path: string, lines: string[], more: Partial<FileDiff> = {}) => {
    useAppStore.setState({ diffFiles: [{ path, status: "Added" }], diffSelectedFile: path });
    mocks.loadFileDiff.mockResolvedValue({
      path,
      is_binary: false,
      hunks: [
        {
          old_start: 0,
          new_start: 1,
          header: `@@ -0,0 +1,${lines.length} @@`,
          lines: lines.map((content, i) => ({
            line_type: "Added", content, old_line_number: null, new_line_number: i + 1,
          })),
        },
      ],
      ...more,
    } satisfies FileDiff);
  };
  const linesShown = () => container.querySelectorAll("code").length;
  const numbered = (count: number) => Array.from({ length: count }, (_, i) => `line ${i + 1}`);

  it("draws only the first of thousands of files, the one asked for, and those that come near", async () => {
    const diffFiles = Array.from({ length: 3000 }, (_, i) => ({ path: `f${i}.ts`, status: "Added" as const }));
    useAppStore.setState({ diffFiles, diffSelectedFile: "f2000.ts" });
    await show();
    expect(cards()).toHaveLength(3000);
    expect(container.querySelectorAll("header")).toHaveLength(41);
    expect(container.querySelectorAll("*").length).toBeLessThan(5000);
    expect(card("f2000.ts").querySelector("header")).toBeTruthy();
    expect(mocks.loadFileDiff).not.toHaveBeenCalled();

    await come("f1500.ts");
    expect(card("f1500.ts").querySelector("code")).toBeTruthy();
    await leave("f1500.ts", 321);
    const gone = cards()[1500];
    expect([gone.childElementCount, gone.style.height]).toEqual([0, "321px"]);
  });

  it("looks at each file only a few times when git looks again, however many there are", async () => {
    let reads = 0;
    const list = () =>
      Array.from({ length: 1000 }, (_, i) => ({
        get path() {
          reads++;
          return `f${i}.ts`;
        },
        status: "Added" as const,
      }));
    useAppStore.setState({ diffFiles: list(), diffSelectedFile: "f900.ts" });
    await show();
    await come("f900.ts");
    reads = 0;
    mocks.loadFileDiff.mockClear();
    await act(async () => useAppStore.setState({ diffFiles: list() }));
    expect(mocks.loadFileDiff).toHaveBeenCalledTimes(1);
    expect(reads / 1000).toBeLessThan(50);
  });

  it("keeps what somebody chose for a file that was out of sight", async () => {
    await show();
    await come("src/a.ts");
    await press(button(card("a.ts"), "changes_unmodified"));
    const before = rows(card("a.ts"));
    await come("docs/b.md");
    await press(button(card("b.md"), "b.md"));
    for (const path of ["src/a.ts", "docs/b.md"]) await leave(path);
    expect(linesShown()).toBe(0);
    for (const path of ["src/a.ts", "docs/b.md"]) await come(path);
    expect(rows(card("a.ts"))).toEqual(before);
    expect(button(card("b.md"), "b.md").getAttribute("aria-expanded")).toBe("false");
  });

  it("leaves a file alone in which somebody selects text, until they let go", async () => {
    await show();
    await come("src/a.ts");
    document.getSelection()!.selectAllChildren(card("a.ts").querySelector("code")!);
    await leave("src/a.ts");
    expect(card("a.ts").textContent).toContain("let a = next;");
    const own = card("a.ts");
    own.getBoundingClientRect = () => ({ height: 77 }) as DOMRect;
    document.getSelection()!.removeAllRanges();
    await come("docs/b.md");
    expect([own.childElementCount, own.style.height]).toEqual([0, "77px"]);
  });

  it("doesn't take a hidden page for one that is far", async () => {
    await show();
    await come("src/a.ts");
    await leave("src/a.ts", 0);
    expect(card("a.ts").textContent).toContain("let a = next;");
  });

  it("asks before it shows very many lines that git doesn't count", async () => {
    newFile("dump.sql", numbered(4000));
    await show();
    await come("dump.sql");
    expect(linesShown()).toBe(0);
    await press(button(card("dump.sql"), "changes_show_many 4000"));
    // Only what is near: the rest is as high as its lines.
    expect(linesShown()).toBe(100);
    const third = (Near.all.at(-1)!.seen as HTMLElement[]).find((el) => el.style.height === "1000px")!;
    await goes(() => third, true);
    expect(third.textContent).toContain("line 101");
    expect(linesShown()).toBe(150);
    await goes(() => third, false, 1040);
    expect(linesShown()).toBe(100);
    expect(third.style.height).toBe("1040px");
  });

  it("shows the beginning of a line that is a whole file", async () => {
    newFile("data.json", ["x".repeat(1_100_000), "short"]);
    await show();
    await come("data.json");
    expect(container.textContent).toContain("changes_line_cut 1098000");
    expect(container.textContent!.length).toBeLessThan(3000);
    expect(container.textContent).toContain("short");
  });

  it("says that there is more when only the beginning was read", async () => {
    newFile("a.sql", ["one"], { truncated: true });
    await show();
    await come("a.sql");
    expect(card("a.sql").textContent).toContain("changes_only_beginning");
    // What follows is not unchanged, only unread.
    useAppStore.setState({ diffFiles: [{ path: "b.sql", status: "Modified", additions: 1, deletions: 1 }] });
    mocks.loadFileDiff.mockResolvedValue({ ...diffOf("b.sql", "next"), truncated: true });
    await act(async () => {});
    await come("b.sql");
    expect(button(card("b.sql"), "changes_unmodified").disabled).toBe(false);
    expect(button(card("b.sql"), "changes_more_lines")).toBeUndefined();
  });
});
