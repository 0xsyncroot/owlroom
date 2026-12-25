// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import type { FileDiff } from "../../types/diff";
import type { Workspace } from "../../types/workspace";
import { ChangesView } from "./ChangesView";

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
  disconnect() {
    this.seen = [];
  }
  come(path: string) {
    const target = this.seen.find((el) =>
      (el as HTMLElement).dataset.changeKey?.startsWith(`${path}\n`),
    );
    if (!target) return;
    const entry = { target, isIntersecting: true } as unknown as IntersectionObserverEntry;
    this.tell([entry], this as unknown as IntersectionObserver);
  }
}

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
  come = (path) => act(async () => Near.all.at(-1)?.come(path));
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
});
