// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { DiffFileTab } from "../../types/diff";
import {
  archiveChatSession,
  listChatSessions,
} from "../../services/tauri";
import { SessionTabs } from "./SessionTabs";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean })
  .IS_REACT_ACT_ENVIRONMENT = true;

vi.mock("../../services/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../services/tauri")>();
  return {
    ...actual,
    listChatSessions: vi.fn(),
    archiveChatSession: vi.fn(),
    renameChatSession: vi.fn(),
    reorderChatSessions: vi.fn(),
    readWorkspaceFileForViewer: vi.fn(),
    getAppSetting: vi.fn().mockResolvedValue(null),
  };
});

vi.mock("@tauri-apps/plugin-dialog", () => ({
  ask: vi.fn(),
}));

vi.mock("react-i18next", () => ({
  initReactI18next: { type: "3rdParty", init: () => {} },
  useTranslation: () => ({
    t: (key: string, values?: Record<string, unknown>) =>
      values?.name ? `${key}:${String(values.name)}` : key,
  }),
}));

const WORKSPACE_ID = "workspace-1";

const listChatSessionsMock = vi.mocked(listChatSessions);
const archiveChatSessionMock = vi.mocked(archiveChatSession);

const mountedRoots: Root[] = [];
const mountedContainers: HTMLElement[] = [];

function makeSession(
  id: string,
  overrides: Partial<ChatSession> = {},
): ChatSession {
  return {
    id,
    workspace_id: WORKSPACE_ID,
    session_id: null,
    name: `Chat ${id}`,
    name_edited: false,
    turn_count: 3,
    sort_order: 0,
    status: "Active",
    created_at: "2026-05-01T00:00:00Z",
    archived_at: null,
    cli_invocation: null,
    agent_status: "Stopped",
    needs_attention: false,
    attention_kind: null,
    ...overrides,
  };
}

const DIFF_TAB: DiffFileTab = { path: "src/lib/diffed.ts", layer: null };
const FILE_PATH = "src/app/opened.ts";

function seedStore(sessions: ChatSession[], selectedId: string) {
  useAppStore.setState({
    workspaces: [makeWorkspace(WORKSPACE_ID)],
    sessionsByWorkspace: { [WORKSPACE_ID]: sessions },
    selectedSessionIdByWorkspaceId: { [WORKSPACE_ID]: selectedId },
    selectedWorkspaceId: WORKSPACE_ID,
    diffTabsByWorkspace: { [WORKSPACE_ID]: [DIFF_TAB] },
    diffSelectedFile: null,
    diffSelectedLayer: null,
    diffStagedFiles: null,
    fileTabsByWorkspace: { [WORKSPACE_ID]: [FILE_PATH] },
    activeFileTabByWorkspace: {},
    tabOrderByWorkspace: {},
    fileBuffers: {},
    chatDrafts: {},
    pendingAttachmentsBySession: {},
  });
}

async function flushEffects() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

async function renderTabs(show?: "files"): Promise<HTMLElement> {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  mountedRoots.push(root);
  mountedContainers.push(container);
  await act(async () => {
    root.render(<SessionTabs workspaceId={WORKSPACE_ID} show={show} />);
  });
  await flushEffects();
  return container;
}

function tabs(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>('[role="tab"]'));
}

async function keyDown(el: HTMLElement, key: string) {
  await act(async () => {
    el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
  });
}

async function click(el: Element) {
  await act(async () => {
    el.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
  await flushEffects();
}

describe("SessionTabs", () => {
  const sessionA = makeSession("a");
  const sessionB = makeSession("b");

  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    listChatSessionsMock.mockResolvedValue([sessionA, sessionB]);
    archiveChatSessionMock.mockResolvedValue(null);
    seedStore([sessionA, sessionB], "a");
  });

  afterEach(async () => {
    for (const root of mountedRoots.splice(0).reverse()) {
      await act(async () => {
        root.unmount();
      });
    }
    for (const container of mountedContainers.splice(0)) {
      container.remove();
    }
  });

  it("shows the open session, then the changes and files", async () => {
    const container = await renderTabs();
    expect(container.querySelector('[role="tablist"]')).not.toBeNull();
    const all = tabs(container);
    expect(all.map((t) => t.textContent)).toEqual([
      "Chat a",
      "rs_tab_changes",
      "opened.ts",
    ]);
    expect(all.map((t) => t.getAttribute("aria-selected"))).toEqual([
      "true",
      "false",
      "false",
    ]);
    expect(all.map((t) => t.tabIndex)).toEqual([0, -1, -1]);
    expect(all.map((t) => t.dataset.sessionTabKey)).toHaveLength(3);
    expect(all.every((t) => t.dataset.sessionTabKey)).toBe(true);
    // A session closes from its row in the sidebar, not from here.
    const closeLabels = all.map((t) =>
      t.querySelector("button[aria-label^='session_close']")?.getAttribute("aria-label"),
    );
    expect(closeLabels).toEqual([
      undefined,
      "session_close_diff",
      "session_close_file",
    ]);
  });

  it("shows the session that is open in place of the one before it", async () => {
    const container = await renderTabs();
    await act(async () => useAppStore.getState().selectSession(WORKSPACE_ID, "b"));
    expect(tabs(container)[0].textContent).toBe("Chat b");
  });

  it("navigates between tabs with arrow keys, Home, and End", async () => {
    const container = await renderTabs();
    // Wraps to the last one, a file. That opens beside the chat, where the
    // strip has the files and the changes.
    await keyDown(tabs(container)[0], "ArrowLeft");
    expect(useAppStore.getState().activeFileTabByWorkspace[WORKSPACE_ID]).toBe(FILE_PATH);
    expect(tabs(container)).toHaveLength(1);

    const beside = await renderTabs("files");
    await keyDown(tabs(beside)[1], "Home");
    expect(useAppStore.getState().diffSelectedFile).toBe(DIFF_TAB.path);
    expect(document.activeElement).toBe(tabs(beside)[0]);
    expect(tabs(beside)[0].getAttribute("aria-selected")).toBe("true");
    expect(tabs(beside)[1].getAttribute("aria-selected")).toBe("false");
    await keyDown(tabs(beside)[0], "End");
    expect(useAppStore.getState().activeFileTabByWorkspace[WORKSPACE_ID]).toBe(FILE_PATH);
    expect(useAppStore.getState().selectedSessionIdByWorkspaceId[WORKSPACE_ID]).toBe("a");
  });

  it("leaves files and changes to the strip beside the chat while they are shown there", async () => {
    const second = "docs/plan.md";
    useAppStore.setState({ fileTabsByWorkspace: { [WORKSPACE_ID]: [FILE_PATH, second] } });
    const chat = await renderTabs();
    const beside = await renderTabs("files");
    await click(tabs(chat)[2]);
    const names = (of: HTMLElement) => tabs(of).map((tab) => tab.textContent);
    expect(names(chat)).toEqual(["Chat a"]);
    expect(names(beside)).toEqual(["rs_tab_changes", "opened.ts", "plan.md"]);
    // The chat is still what is open on its side.
    expect(tabs(chat)[0].getAttribute("aria-selected")).toBe("true");
    expect(tabs(beside)[1].getAttribute("aria-selected")).toBe("true");

    await keyDown(tabs(beside)[1], "ArrowRight");
    expect(useAppStore.getState().activeFileTabByWorkspace[WORKSPACE_ID]).toBe(second);
    expect(document.activeElement).toBe(tabs(beside)[2]);

    // The changes take the file's place. Nothing that was open is lost.
    await click(tabs(beside)[0]);
    expect(useAppStore.getState().activeFileTabByWorkspace[WORKSPACE_ID] ?? null).toBeNull();
    expect(names(chat)).toEqual(["Chat a"]);
    expect(names(beside)).toEqual(["rs_tab_changes", "opened.ts", "plan.md"]);

    // Once nothing shows beside the chat, its own strip has all of them.
    await act(async () => useAppStore.getState().setDiffSelectedFile(null));
    expect(names(chat)).toEqual(["Chat a", "rs_tab_changes", "opened.ts", "plan.md"]);
  });

  it("selects a tab on click and Enter", async () => {
    const container = await renderTabs();
    await click(tabs(container)[1]);
    expect(useAppStore.getState().diffSelectedFile).toBe(DIFF_TAB.path);
    // The changes stay beside the chat.
    await keyDown(tabs(container)[0], "Enter");
    expect(useAppStore.getState().diffSelectedFile).toBe(DIFF_TAB.path);
    expect(tabs(container)[0].getAttribute("aria-selected")).toBe("true");
  });

  it("closes diff and clean file tabs via their close buttons", async () => {
    const container = await renderTabs();
    await click(tabs(container)[1].querySelector("button")!);
    expect(useAppStore.getState().diffTabsByWorkspace[WORKSPACE_ID]).toEqual([]);
    const fileTab = tabs(container).find((t) => t.textContent === "opened.ts")!;
    await click(fileTab.querySelector("button[aria-label='session_close_file']")!);
    expect(useAppStore.getState().fileTabsByWorkspace[WORKSPACE_ID]).toEqual([]);
    expect(archiveChatSessionMock).not.toHaveBeenCalled();
  });

  it("opens the context menu and closes other tabs", async () => {
    const container = await renderTabs();
    await act(async () => {
      tabs(container)[1].dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, clientX: 10, clientY: 10 }),
      );
    });
    const labels = Array.from(document.body.querySelectorAll("button")).map(
      (b) => b.textContent,
    );
    expect(labels).toEqual(
      expect.arrayContaining([
        "tab_close",
        "tab_close_others",
        "tab_close_to_right",
        "tab_close_all",
      ]),
    );
  });

  it("opens the session's own menu from its tab", async () => {
    const container = await renderTabs();
    await act(async () => {
      tabs(container)[0].dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }),
      );
    });
    expect(useAppStore.getState().rowMenu).toMatchObject({ kind: "session", place: "header", sessionId: "a" });
    useAppStore.setState({ rowMenu: null });
  });
});
