// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { Workspace } from "../../types/workspace";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { useNoticeClicks } from "./useNoticeClicks";

const listeners = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, on: (event: { payload: unknown }) => void) => {
    listeners.set(name, on);
    return () => listeners.delete(name);
  },
}));

function App() {
  useNoticeClicks();
  return null;
}

const chat = (id: string) =>
  ({ id, workspace_id: "w1", name: id, status: "Active" }) as ChatSession;

beforeEach(() =>
  useAppStore.setState({
    workspaces: [{ id: "w1", name: "w1" } as Workspace],
    selectedWorkspaceId: "w0",
    selectedSessionIdByWorkspaceId: { w1: "s1" },
    sessionsByWorkspace: { w1: [chat("s1"), chat("s2")] },
  }),
);
afterEach(cleanupUi);

it("opens the session a notice is about, not the first one of its folder", async () => {
  await renderUi(<App />);
  await actUi(() => listeners.get("notice-open-session")?.({ payload: ["w1", "s2"] }));
  const s = useAppStore.getState();
  expect(s.selectedWorkspaceId).toBe("w1");
  expect(s.selectedSessionIdByWorkspaceId.w1).toBe("s2");
  await cleanupUi();
  expect(listeners.size).toBe(0);
});

it("ignores an old notice about a folder that is gone", async () => {
  await renderUi(<App />);
  await actUi(() => listeners.get("notice-open-session")?.({ payload: ["old", "s9"] }));
  expect(useAppStore.getState().selectedWorkspaceId).toBe("w0");
});
