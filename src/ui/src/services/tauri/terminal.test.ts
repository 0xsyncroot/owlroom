import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const sendRemoteCommand = vi.fn();
const invoke = vi.fn();

vi.mock("./remote", () => ({
  sendRemoteCommand: (...args: unknown[]) => sendRemoteCommand(...args),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

import { forgetRemotePtys, spawnPty } from "./pty";
import { setRemoteRoutingResolver } from "./remoteRouting";
import {
  createTerminalTab,
  deleteTerminalTab,
  ensureClaudetteTerminalTab,
  listTerminalTabs,
  updateTerminalTabOrder,
} from "./terminal";

const REMOTE = "remote-ws";

describe("terminal tabs in a remote workspace", () => {
  beforeEach(() => {
    sendRemoteCommand.mockReset();
    invoke.mockReset();
    // The local database has no row for the remote workspace.
    invoke.mockRejectedValue("FOREIGN KEY constraint failed");
    setRemoteRoutingResolver({
      connectionForWorkspace: (id) => (id.startsWith("remote-") ? "conn-1" : null),
      connectionForSession: () => null,
    });
  });

  afterEach(() => {
    forgetRemotePtys("conn-1");
    setRemoteRoutingResolver({
      connectionForWorkspace: () => null,
      connectionForSession: () => null,
    });
  });

  it("opens a tab in memory instead of the local database", async () => {
    const first = await createTerminalTab(REMOTE);
    const second = await createTerminalTab(REMOTE);
    expect(first.id).toBeLessThan(0);
    expect(second.id).toBeLessThan(0);
    expect(second.id).not.toBe(first.id);
    expect(first).toMatchObject({ workspace_id: REMOTE, title: "Terminal 1", is_script_output: false });
    expect(second.title).toBe("Terminal 2");
    expect(second.sort_order).toBeGreaterThan(first.sort_order);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("lists, reorders and deletes its tabs without a database call", async () => {
    const a = await createTerminalTab(REMOTE);
    const b = await createTerminalTab(REMOTE);
    await updateTerminalTabOrder(REMOTE, [b.id, a.id]);
    expect((await listTerminalTabs(REMOTE)).map((t) => t.id)).toEqual([b.id, a.id]);
    expect((await listTerminalTabs(REMOTE)).map((t) => t.sort_order)).toEqual([0, 1]);
    await deleteTerminalTab(b.id);
    expect((await listTerminalTabs(REMOTE)).map((t) => t.id)).toEqual([a.id]);
    expect(await listTerminalTabs("remote-other")).toEqual([]);
    // A freed title is used again, as the local command does.
    expect((await createTerminalTab(REMOTE)).title).toBe("Terminal 2");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("has no setup terminal to show", async () => {
    expect(await ensureClaudetteTerminalTab(REMOTE, "s1")).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("forgets the tabs of a dropped connection", async () => {
    await createTerminalTab(REMOTE);
    forgetRemotePtys("conn-1");
    expect(await listTerminalTabs(REMOTE)).toEqual([]);
  });

  it("still uses the database for a local workspace", async () => {
    invoke.mockResolvedValue({ id: 7 });
    expect(await createTerminalTab("local-ws")).toEqual({ id: 7 });
    expect(invoke).toHaveBeenLastCalledWith("create_terminal_tab", { workspaceId: "local-ws" });
    await deleteTerminalTab(7);
    expect(invoke).toHaveBeenLastCalledWith("delete_terminal_tab", { id: 7 });
    await updateTerminalTabOrder("local-ws", [7]);
    expect(invoke).toHaveBeenLastCalledWith("update_terminal_tab_order", {
      workspaceId: "local-ws",
      tabIds: [7],
    });
  });
});

describe("shell output", () => {
  const output = { onmessage: () => {} } as unknown as Parameters<typeof spawnPty>[6];

  beforeEach(() => {
    sendRemoteCommand.mockReset().mockResolvedValue({ pty_id: 3 });
    invoke.mockReset().mockResolvedValue(4);
    setRemoteRoutingResolver({
      connectionForWorkspace: (id) => (id === REMOTE ? "conn-1" : null),
      connectionForSession: () => null,
    });
  });

  it("is sent through the given channel, here and on a paired machine", async () => {
    expect(await spawnPty("/w", "n", "local-ws", "/r", "main", "b", output)).toBe(4);
    expect(invoke.mock.calls[0][1]).toMatchObject({ workspaceId: "local-ws", onOutput: output });
    expect(await spawnPty("/w", "n", REMOTE, "/r", "main", "b", output)).toBe(3);
    expect(sendRemoteCommand).toHaveBeenCalledWith(
      "conn-1",
      "spawn_pty",
      { workspace_id: REMOTE, cwd: "/w" },
      output,
    );
  });
});
