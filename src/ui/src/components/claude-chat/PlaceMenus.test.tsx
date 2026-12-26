// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { Repository } from "../../types/repository";
import type { Workspace } from "../../types/workspace";
import { cleanupUi, renderUi } from "../ui/test-render";
import { EMPTY_CHAT } from "./chatState";
import { folderName, siteName } from "./place";
import { PlaceMenus } from "./PlaceMenus";

const calls = vi.hoisted(() => ({
  copy: vi.fn(),
  dialog: vi.fn(),
  send: vi.fn(),
  folder: vi.fn(),
  url: vi.fn(),
  site: vi.fn(),
  branches: vi.fn(),
  newIn: vi.fn(),
  terminal: vi.fn(),
}));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: calls.copy }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: calls.dialog }));
vi.mock("../claude-session/sendClaudePrompt", () => ({ sendClaudePrompt: calls.send }));
vi.mock("../sidebar/workspaceActions", async (original) => ({
  ...(await original<object>()),
  createProjectSession: calls.newIn,
}));
vi.mock("../terminal/terminalTabActions", async (original) => ({
  ...(await original<object>()),
  openNewTerminalTab: calls.terminal,
}));
vi.mock("../../services/tauri", async (original) => ({
  ...(await original<object>()),
  openInEditor: calls.folder,
  openUrl: calls.url,
  getRepoWebUrl: calls.site,
  listFolderBranches: calls.branches,
}));

const WSL = "\\\\wsl.localhost\\Ubuntu-24.04\\root\\shop";
let box: HTMLElement;
const show = async (over: Partial<Workspace> = {}) => {
  const workspace = {
    id: "w1",
    repository_id: "r1",
    branch_name: "main",
    worktree_path: WSL,
    remote_connection_id: null,
    in_project: true,
    ...over,
  } as Workspace;
  useAppStore.setState({
    workspaces: [workspace],
    repositories: ["shop", "site", "tools"].map((name, i) => ({ id: `r${i + 1}`, name }) as Repository),
  });
  box = (await renderUi(<PlaceMenus sessionId="s1" workspaceId="w1" />)).container;
};
const buttons = () => [...document.querySelectorAll("button")];
const press = (text: string) =>
  act(async () => buttons().find((b) => b.textContent?.startsWith(text))!.click());
const items = () =>
  [...document.querySelectorAll('[role="menu"] button')].map((item) => item.textContent);

beforeEach(() => {
  for (const call of Object.values(calls)) call.mockReset().mockResolvedValue(null);
  document.documentElement.dataset.platform = "windows";
  calls.branches.mockResolvedValue(["fix/one", "main"]);
  useAppStore.setState({
    claudeSessions: { s1: { state: "idle" } as never },
    claudeSessionEnds: {},
    claudeChats: {},
  });
});
afterEach(cleanupUi);

it("opens, copies and changes the folder that Claude works in", async () => {
  calls.site.mockResolvedValue("https://github.com/me/shop");
  await show();
  await press("shop");
  expect(items()).toEqual([
    "Show in Explorer",
    "Open repository on GitHub",
    "Copy path",
    "Change folder…",
    "Add folder…",
    "Open in terminal pane",
  ]);
  await press("Copy path");
  expect(calls.copy).toHaveBeenCalledWith(WSL);
  await press("shop");
  await press("Show in");
  expect(calls.folder).toHaveBeenCalledWith(WSL);
  await press("shop");
  calls.dialog.mockResolvedValue("C:\\work\\my docs");
  await press("Change folder");
  await press("shop");
  await press("Add folder");
  expect(calls.send.mock.calls).toEqual([
    ["s1", "/cd C:\\work\\my docs"],
    ["s1", "/add-dir C:\\work\\my docs"],
  ]);
  // Asked in the chat, not in the terminal.
  expect(useAppStore.getState().claudeCommands.s1.menuAfterMs).toBeGreaterThan(5000);
});

it("shows where Claude is after it was sent to another folder", async () => {
  await show();
  const moved_to = { folder: "/work/other", branch: null };
  await act(async () => useAppStore.setState({ claudeChats: { s1: { ...EMPTY_CHAT, moved_to } } }));
  expect(box.textContent).toBe("otherUbuntu-24.04");
  await press("other");
  expect(items()).not.toContain("Open repository on GitHub");
});

it("asks Claude for another branch, and copies the name of this one", async () => {
  await show();
  await press("main");
  await press("Switch branch");
  await press("fix/one");
  expect(calls.send.mock.calls).toEqual([["s1", "Switch to the branch `fix/one`."]]);
  await press("main");
  await press("Copy branch name");
  expect(calls.copy).toHaveBeenCalledWith("main");
});

it("finds one of many branches by its name", async () => {
  calls.branches.mockResolvedValue(["main", ...Array.from({ length: 30 }, (_, i) => `fix/${i}`)]);
  await show();
  await press("main");
  await press("Switch branch");
  const field = document.querySelector<HTMLInputElement>('input[type="search"]')!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "FIX/17");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  expect(items().slice(2)).toEqual(["fix/17"]);
  await act(async () =>
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })),
  );
  expect(calls.send.mock.calls[0][1]).toContain("fix/17");
});

it("starts a session in another project", async () => {
  await show();
  await press("Ubuntu-24.04");
  await press("New session in");
  await press("tools");
  expect(calls.newIn).toHaveBeenCalledWith("r3");
});

it("opens no session on a computer where only the person there does", async () => {
  useAppStore.setState({ remoteConnections: [{ id: "far", name: "Hung" } as never] });
  const menu = async (closedToNewSessions: string[]) => {
    await show({ remote_connection_id: "far", worktree_path: "/home/a/shop" });
    useAppStore.setState((s) => ({
      closedToNewSessions,
      repositories: s.repositories.map((r) => (r.id === "r3" ? { ...r, remote_connection_id: "far" } : r)),
    }));
    await press("Hung");
    const top = items();
    await press("New session in");
    const all = items();
    await cleanupUi();
    return { top, projects: all.filter((name) => name === "site" || name === "tools") };
  };
  expect(await menu([])).toEqual({ top: ["New session", "New session in"], projects: ["site", "tools"] });
  expect(await menu(["far"])).toEqual({ top: ["New session in"], projects: ["site"] });
  useAppStore.setState({ closedToNewSessions: [], remoteConnections: [] });
});

it("offers on somebody else's computer only what works from here", async () => {
  await show({ remote_connection_id: "far", worktree_path: "/home/a/shop" });
  await press("shop");
  expect(items()).toEqual(["Copy path"]);
  await press("Copy path");
  await press("main");
  expect(items()).toEqual(["Copy branch name"]);
  expect(calls.site).not.toHaveBeenCalled();
  expect(calls.branches).not.toHaveBeenCalled();
});

it("names folders and sites as people do", () => {
  expect([WSL, "/a/b/", "C:\\"].map(folderName)).toEqual(["shop", "b", "C:"]);
  expect(siteName("https://github.com/a/b")).toBe("GitHub");
  expect(siteName("https://tfs.example.com/a")).toBe("tfs.example.com");
});
