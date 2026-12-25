// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { Workspace } from "../../types";
import { __testing as workspaceFileCache } from "../../utils/workspaceFileCache";
import { CommandPalette } from "./CommandPalette";

type Args = { connectionId?: string; method?: string; params?: unknown };
const invoke = vi.hoisted(() =>
  vi.fn<(command: string, args?: Args) => Promise<unknown>>(() => Promise.resolve(null)),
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
    invoke.mockImplementation(async (command, args) => {
      if (command === "list_workspace_files") throw "Workspace not found";
      if (args?.method === "list_workspace_files") return { mark: "m1", files: ["docs/plan.md"] };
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

  it("asks that machine for the files, and not this one", () => {
    expect(box.textContent).toContain("plan.md");
    expect(box.textContent).not.toContain("not found");
    expect(invoke.mock.calls.map(([command]) => command)).not.toContain("list_workspace_files");
    const asked = invoke.mock.calls.find(([, args]) => args?.method === "list_workspace_files");
    expect(asked?.[1]).toMatchObject({ connectionId: "c1", params: { workspace_id: "w1" } });
  });
});
