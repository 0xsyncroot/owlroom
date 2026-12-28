// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DiffFile } from "../../types/diff";
import { ChangesPanel, type ChangesPanelProps } from "./ChangesPanel";

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean })
  .IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;
let box: HTMLElement;

const files = (folder: string, count: number): DiffFile[] =>
  Array.from({ length: count }, (_, i) => ({ path: `${folder}/f${i}.ts`, status: "Added" }));
const props = (more: Partial<ChangesPanelProps>): ChangesPanelProps => ({
  workspaceId: "w",
  diffFiles: files("all", 1),
  diffStagedFiles: null,
  diffLoading: false,
  commitHistory: null,
  diffSelectedFile: null,
  diffSelectedLayer: null,
  diffSelectedCommitHash: null,
  localGitOpsEnabled: true,
  gitOpInFlight: false,
  onOpenDiff: vi.fn(),
  onOpenCommitFile: vi.fn(),
  onOpenFile: vi.fn(),
  onStage: vi.fn(),
  onUnstage: vi.fn(),
  onStageAll: vi.fn(),
  onUnstageAll: vi.fn(),
  onRequestDiscard: vi.fn(),
  onRequestBulkDiscard: vi.fn(),
  onDiscardContextMenu: vi.fn(),
  ...more,
});
const show = (more: Partial<ChangesPanelProps>) =>
  act(async () => root.render(<ChangesPanel {...props(more)} />));
const names = () => [...box.querySelectorAll("[title$='.ts']")].map((el) => el.getAttribute("title"));
const press = (text: string) =>
  act(async () => [...box.querySelectorAll("button")].find((b) => b.textContent?.includes(text))!.click());

beforeEach(() => {
  box = document.createElement("div");
  document.body.appendChild(box);
  root = createRoot(box);
});

afterEach(async () => {
  await act(async () => root.unmount());
  box.remove();
});

it("draws only the first of thousands of files, and counts them all", async () => {
  const onStageAll = vi.fn();
  const unstaged = files("changed", 5);
  const diffStagedFiles = { committed: [], staged: [], unstaged, untracked: files("new", 3000) };
  await show({ diffFiles: files("all", 3005), diffStagedFiles, onStageAll });
  expect(names()).toHaveLength(40);
  expect(names().slice(4, 6)).toEqual(["changed/f4.ts", "new/f0.ts"]);
  expect(box.textContent).toContain("3000");
  await act(async () => box.querySelector<HTMLElement>("[aria-label='Stage all']")!.click());
  expect(onStageAll).toHaveBeenCalledWith(unstaged);
});

it("does the same for a list without groups, and for commits", async () => {
  await show({ diffFiles: files("all", 3000) });
  expect(names()).toHaveLength(40);

  const commits = Array.from({ length: 500 }, (_, i) => ({
    hash: `hash${i}`,
    short_hash: `h${i}`,
    subject: `Change ${i}`,
    author: "Mai",
    date: "2026-12-01T00:00:00Z",
    files: files(`of${i}`, 2000),
  }));
  const onOpenCommitFile = vi.fn();
  const diffStagedFiles = { committed: files("all", 1), staged: [], unstaged: [], untracked: [] };
  await show({ diffStagedFiles, commitHistory: commits, onOpenCommitFile });
  await press("Commits");
  expect(box.textContent!.match(/Change \d+/g)).toHaveLength(40);
  await press("Change 3");
  const rows = [...box.querySelectorAll<HTMLElement>("span")].filter((el) => /^of3\/f\d+\.ts$/.test(el.textContent!));
  expect(rows).toHaveLength(40);
  await act(async () => rows[7].click());
  expect(onOpenCommitFile).toHaveBeenCalledWith(commits[3].files[7], "hash3");
});
