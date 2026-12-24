// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { Workspace } from "../../types";
import { __testing as workspaceFileCache } from "../../utils/workspaceFileCache";
import { CommandPalette } from "./CommandPalette";

const invoke = vi.hoisted(() =>
  vi.fn<(command: string) => Promise<unknown>>(() => Promise.resolve(null)),
);
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke,
}));

const workspace: Workspace = {
  id: "w1",
  repository_id: "r1",
  name: "w1",
  branch_name: "main",
  worktree_path: null,
  status: "Active",
  agent_status: "Idle",
  status_line: "",
  created_at: "2026-01-01T00:00:00Z",
  sort_order: 0,
  input_values: null,
  remote_connection_id: "c1",
};

describe("CommandPalette in a paired machine's workspace", () => {
  const box = document.createElement("div");
  let unmount: () => void;

  beforeEach(async () => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.spyOn(console, "error").mockImplementation(() => {});
    workspaceFileCache.reset();
    invoke.mockImplementation(async (command) => {
      if (command === "list_workspace_files") throw "Workspace not found";
      return null;
    });
    useAppStore.setState({
      workspaces: [workspace],
      selectedWorkspaceId: "w1",
      commandPaletteInitialMode: "file",
    });
    document.body.append(box);
    const root = createRoot(box);
    unmount = () => root.unmount();
    await act(async () => root.render(<CommandPalette />));
  });

  afterEach(async () => {
    await act(async () => unmount());
    box.remove();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("says where the files are instead of asking this machine for them", () => {
    expect(box.textContent).toContain("Files are only on the machine that runs this session.");
    expect(box.textContent).not.toContain("not found");
    expect(invoke.mock.calls.map(([command]) => command)).not.toContain("list_workspace_files");
  });
});
