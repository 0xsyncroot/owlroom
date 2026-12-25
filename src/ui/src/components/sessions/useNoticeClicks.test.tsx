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

const clicked = vi.hoisted(() => ({ now: null as unknown }));
vi.mock("../../services/tauri/notices", () => ({
  takeClickedNotice: async () => {
    const notice = clicked.now;
    clicked.now = null;
    return notice;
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

const click = (workspace_id: string, chat_session_id: string) => {
  clicked.now = { workspace_id, chat_session_id };
  return actUi(() => listeners.get("notice-clicked")?.({ payload: null }));
};
const arrives = (id: string) =>
  actUi(() =>
    useAppStore.setState((s) => ({
      workspaces: [...s.workspaces, { id, name: id } as Workspace],
      sessionsByWorkspace: { ...s.sessionsByWorkspace, [id]: [{ ...chat("s9"), workspace_id: id }] },
    })),
  );
const selected = () => useAppStore.getState().selectedWorkspaceId;

it("opens the session a notice is about, not the first one of its folder", async () => {
  await renderUi(<App />);
  await click("w1", "s2");
  expect(selected()).toBe("w1");
  expect(useAppStore.getState().selectedSessionIdByWorkspaceId.w1).toBe("s2");
  await cleanupUi();
  expect(listeners.size).toBe(0);
});

it("waits for the machine that has it when the click started the app", async () => {
  clicked.now = { workspace_id: "far", chat_session_id: "s9" };
  await renderUi(<App />);
  await arrives("other");
  expect(selected()).toBe("w0");
  await arrives("far");
  expect(selected()).toBe("far");
  expect(useAppStore.getState().selectedSessionIdByWorkspaceId.far).toBe("s9");
});

it("takes nobody away from what they do meanwhile", async () => {
  await renderUi(<App />);
  await click("far", "s9");
  await actUi(() => window.dispatchEvent(new Event("pointerdown")));
  await arrives("far");
  expect(selected()).toBe("w0");
});

it("ignores an old notice about a folder that is gone", async () => {
  await renderUi(<App />);
  await click("old", "s9");
  expect(selected()).toBe("w0");
});
