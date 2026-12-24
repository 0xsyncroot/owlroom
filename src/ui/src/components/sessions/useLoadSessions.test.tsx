// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({ list: vi.fn() }));
vi.mock("../../services/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauri")>()),
  listChatSessions: calls.list,
}));

import { useAppStore } from "../../stores/useAppStore";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { useLoadSessions } from "./useLoadSessions";

function Probe() {
  useLoadSessions();
  return null;
}
const asked = () => calls.list.mock.calls.map(([id]) => id as string);
const settle = () => actUi(async () => void (await new Promise((done) => setTimeout(done, 5))));

beforeEach(() => {
  calls.list.mockReset().mockResolvedValue([]);
  useAppStore.setState({
    workspaces: [makeWorkspace("a"), makeWorkspace("b"), makeWorkspace("old", { status: "Archived" })],
    selectedWorkspaceId: null,
    sessionsByWorkspace: {},
    sessionsLoadedByWorkspace: { a: true },
    pendingCreates: {},
    pendingForks: {},
    sidebarShowArchived: false,
  });
});
afterEach(cleanupUi);

describe("the sessions of the rows", () => {
  it("loads those that are shown and not loaded, once", async () => {
    await renderUi(<Probe />);
    await settle();
    expect(asked()).toEqual(["b"]);
    await actUi(() => useAppStore.setState((s) => ({ workspaces: [...s.workspaces, makeWorkspace("c")] })));
    await settle();
    expect(asked()).toEqual(["b", "c"]);
  });

  it("loads again the one that is opened", async () => {
    await renderUi(<Probe />);
    await settle();
    calls.list.mockClear();
    await actUi(() => useAppStore.setState({ selectedWorkspaceId: "a" }));
    await settle();
    expect(asked()).toEqual(["a"]);
  });

  it("loads archived ones only while they are shown", async () => {
    await renderUi(<Probe />);
    await settle();
    await actUi(() => useAppStore.setState({ sidebarShowArchived: true }));
    await settle();
    expect(asked()).toContain("old");
  });
});
