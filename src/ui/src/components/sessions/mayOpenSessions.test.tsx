// @vitest-environment happy-dom

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import i18n from "../../i18n";

const tauri = vi.hoisted(() => ({
  connectRemote: vi.fn(),
  createChatSession: vi.fn(),
  sendRemoteCommand: vi.fn(),
  setRemoteAutoConnect: vi.fn(),
}));
vi.mock("../../services/tauri", async (original) => ({ ...(await original<object>()), ...tauri }));
vi.mock("@tauri-apps/api/core", async (original) => ({ ...(await original<object>()), invoke: async (command: string) => (command.startsWith("list_") ? [] : null) }));
vi.mock("../chat/remotePendingControls", () => ({ hydrateConnectionPendingControls: vi.fn() }));

import { executeNewTab } from "../../hotkeys/contextActions";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { Repository } from "../../types/repository";
import type { RemoteInitialData } from "../../types/remote";
import type { PinnedPrompt } from "../../services/tauri";
import { usePinnedPromptLaunch } from "../chat/composer/usePinnedPromptLaunch";
import { ProjectHeader } from "../sidebar/ProjectHeader";
import { connectRemoteConnection } from "../sidebar/remoteConnectionActions";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { createProjectSession } from "../sidebar/workspaceActions";
import { WorkspaceRow } from "../sidebar/WorkspaceRow";
import { cleanupUi, renderUi } from "../ui/test-render";
import { mayOpenSessions, mayOpenSessionsIn } from "./mayOpenSessions";
import { RowMenu } from "./RowMenu";
import { createNestedSession } from "./sessionActions";

const store = () => useAppStore.getState();
const REPO = { id: "r1", name: "shop", path: "/shop", path_valid: true, icon: null } as unknown as Repository;

const SHOWN = {
  id: "s1", workspace_id: "w1", session_id: null, name: "Fix the cart", name_edited: true, turn_count: 1,
  sort_order: 0, status: "Active", created_at: "2026-01-01T00:00:00Z", archived_at: null, cli_invocation: null,
  agent_status: "Idle", needs_attention: false, attention_kind: null,
} satisfies ChatSession;

/** Connect to a computer whose app says `may_open_sessions`. */
const connect = async (may_open_sessions?: boolean) => {
  const data: RemoteInitialData = {
    repositories: [REPO],
    workspaces: [makeWorkspace("w1", { repository_id: "r1", in_project: true })],
    worktree_base_dir: "",
    default_branches: {},
    last_messages: [],
    ...(may_open_sessions !== undefined && { may_open_sessions }),
  };
  tauri.connectRemote.mockResolvedValue(data);
  await connectRemoteConnection("far");
};
const labels = async () => {
  const far = store().repositories.find((r) => r.id === "r1")!;
  const { container } = await renderUi(
    <>
      <ProjectHeader repo={far} collapsed={false} onOpen={() => {}} />
      <WorkspaceRow
        workspaceId="w1"
        selected={false}
        dragEnabled={false}
        isDragging={false}
        dropPlacement={null}
        actions={{ onPointer: vi.fn(), justDragged: () => false }}
      />
    </>,
  );
  return [...container.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"));
};
const menu = async (rowMenu: object) => {
  useAppStore.setState({ rowMenu: { x: 0, y: 0, ...rowMenu } as never });
  await renderUi(<RowMenu />);
  const names = [...document.querySelectorAll('[role="menuitem"]')].map((item) => item.textContent ?? "");
  await cleanupUi();
  return names;
};
const PROJECT = { kind: "project", repoId: "r1" };
const SESSION = { kind: "session", workspaceId: "w1", sessionId: "s1", place: "sidebar" };

beforeEach(async () => {
  await i18n.loadNamespaces(["sidebar", "chat"]);
  for (const fn of Object.values(tauri)) fn.mockReset().mockResolvedValue(undefined);
  useAppStore.setState({
    remoteConnections: [{ id: "far", name: "Hung", auto_connect: true } as never],
    sessionsByWorkspace: { w1: [SHOWN] },
    toasts: [],
  });
});
afterEach(async () => {
  await cleanupUi();
  store().clearRemoteData("far");
  useAppStore.setState({ rowMenu: null, selectedWorkspaceId: null, sessionsByWorkspace: {}, remoteConnections: [] });
});

it("has a plus and menu items on a machine that allows it, or doesn't say", async () => {
  for (const says of [true, undefined]) {
    await connect(says);
    expect(await labels()).toEqual(expect.arrayContaining(["New session", "New session on the same files"]));
    await cleanupUi();
    expect(await menu(PROJECT)).toContain("New session");
    expect((await menu(SESSION)).some((name) => name.startsWith("New session on the same files"))).toBe(true);
  }
});

it("has none where only the person there opens sessions", async () => {
  await connect(false);
  const shown = await labels();
  expect(shown.filter((label) => label?.startsWith("New session"))).toEqual([]);
  // The rest of the row stays.
  expect(shown.filter((label) => label?.includes("Fix the cart"))).not.toEqual([]);
  await cleanupUi();
  expect(await menu(PROJECT)).toEqual(["Copy path"]);
  const items = await menu(SESSION);
  expect(items.filter((name) => name.startsWith("New session"))).toEqual([]);
  expect(items.length).toBeGreaterThan(2);
});

it("says so when a shortcut asks for one, and asks nobody", async () => {
  await connect(false);
  useAppStore.setState({ selectedWorkspaceId: "w1" });
  const said = () => store().toasts.map((toast) => toast.message);
  const only = i18n.t("sidebar:session_only_host_opens");
  await createProjectSession("r1");
  expect(said()).toEqual([only]);
  await createNestedSession("w1");
  executeNewTab();
  expect(said().every((message) => message === only)).toBe(true);
  expect(tauri.createChatSession).not.toHaveBeenCalled();
  expect(tauri.sendRemoteCommand).not.toHaveBeenCalled();
});

it("starts no pinned prompt that wants its own session, and leaves the others alone", async () => {
  await connect(false);
  const onSend = vi.fn(async () => {});
  const cancelVoice = vi.fn();
  let launch!: (pin: PinnedPrompt) => void;
  function Bar() {
    launch = usePinnedPromptLaunch({
      onSend,
      pendingAttachments: [],
      cancelVoice,
      selectedWorkspaceId: "w1",
      sessionId: "s1",
      setPendingAttachmentsBoth: vi.fn(),
      setComposerMode: vi.fn(),
      setChatInput: vi.fn(),
      textareaRef: { current: null },
      mentionedFilesRef: { current: new Set<string>() },
      t: i18n.getFixedT(null, "chat"),
    });
    return null;
  }
  await renderUi(<Bar />);
  const pin = { id: 1, display_name: "Review", prompt: "Review it", auto_send: true } as PinnedPrompt;
  launch({ ...pin, new_session: true });
  expect(store().toasts.map((toast) => toast.message)).toEqual([i18n.t("sidebar:session_only_host_opens")]);
  expect(cancelVoice).not.toHaveBeenCalled();
  launch({ ...pin, new_session: false });
  await vi.waitFor(() => expect(onSend).toHaveBeenCalledTimes(1));
  expect(tauri.createChatSession).not.toHaveBeenCalled();
  expect(tauri.sendRemoteCommand).not.toHaveBeenCalled();
});

it("is only about that machine, and only while it is connected", async () => {
  await connect(false);
  expect(mayOpenSessions(store(), "far")).toBe(false);
  expect(mayOpenSessionsIn(store(), "w1")).toBe(false);
  expect(mayOpenSessions(store(), null)).toBe(true);
  expect(mayOpenSessions(store(), "other")).toBe(true);
  // It was updated or changed its mind.
  await connect(true);
  expect(mayOpenSessions(store(), "far")).toBe(true);
  await connect(false);
  await connect(false);
  expect(store().closedToNewSessions).toEqual(["far"]);
  store().clearRemoteData("far");
  expect(store().closedToNewSessions).toEqual([]);
});
