import { beforeEach, describe, expect, it, vi } from "vitest";

const deleteTerminalTab = vi.hoisted(() => vi.fn(async () => undefined));
vi.mock("../../services/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauri")>()),
  deleteTerminalTab,
}));

import { useAppStore } from "../../stores/useAppStore";
import type { TerminalTab } from "../../types/terminal";
import { handlePtyExit } from "./ptyExit";

const tab = (id: number): TerminalTab => ({
  id,
  workspace_id: "w1",
  title: `Terminal ${id}`,
  kind: "pty",
  is_script_output: false,
  sort_order: id,
  created_at: "2026-01-01T00:00:00Z",
});

describe("handlePtyExit", () => {
  beforeEach(() => {
    deleteTerminalTab.mockClear();
    useAppStore.setState({
      terminalTabs: { w1: [tab(1), tab(2)] },
      terminalPaneTrees: {
        1: { kind: "leaf", id: "a", ptyId: 10 },
        2: {
          kind: "split",
          id: "split",
          direction: "horizontal",
          sizes: [50, 50],
          children: [
            { kind: "leaf", id: "b", ptyId: 20 },
            { kind: "leaf", id: "c", ptyId: 21 },
          ],
        },
      },
      activeTerminalPaneId: { 1: "a", 2: "b" },
      workspaceTerminalCommands: { w1: { 10: "ls" } },
    });
  });

  it("closes the tab of its only pane, once", () => {
    handlePtyExit(10);
    handlePtyExit(10);
    expect(deleteTerminalTab).toHaveBeenCalledTimes(1);
    expect(deleteTerminalTab).toHaveBeenCalledWith(1);
    const s = useAppStore.getState();
    expect(s.terminalTabs.w1.map((t) => t.id)).toEqual([2]);
    expect(s.workspaceTerminalCommands.w1 ?? {}).not.toHaveProperty("10");
  });

  it("closes one pane of a split and keeps the tab", () => {
    handlePtyExit(20);
    expect(deleteTerminalTab).not.toHaveBeenCalled();
    const s = useAppStore.getState();
    expect(s.terminalTabs.w1).toHaveLength(2);
    expect(s.terminalPaneTrees[2]).toMatchObject({ kind: "leaf", id: "c" });
  });
});
