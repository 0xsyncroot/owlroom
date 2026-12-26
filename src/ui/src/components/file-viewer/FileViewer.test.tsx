// @vitest-environment happy-dom

import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useAppStore } from "../../stores/useAppStore";
import {
  fileBufferKey,
  makeUnloadedBuffer,
} from "../../stores/slices/fileTreeSlice";
import type { Workspace } from "../../types";
import { FileViewer } from "./FileViewer";

const serviceMocks = vi.hoisted(() => ({
  loadDiffFiles: vi.fn(),
  openRemoteFileInBrowser: vi.fn(),
  readAgentManagedFile: vi.fn(),
  readWorkspaceFileBytes: vi.fn(),
  readWorkspaceFileForViewer: vi.fn(),
  writeWorkspaceFile: vi.fn(),
}));

vi.mock("../../services/tauri", async (original) => ({
  ...(await original<typeof import("../../services/tauri")>()),
  ...serviceMocks,
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: async (command: string) => (command === "page_key" ? "the-key" : null),
}));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));
vi.mock("../chat/SessionTabs", () => ({
  SessionTabs: () => <div data-testid="session-tabs" />,
}));
vi.mock("./MonacoEditor", () => ({
  MonacoEditor: () => <div data-testid="monaco-editor" />,
}));

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean })
  .IS_REACT_ACT_ENVIRONMENT = true;

const WS = "workspace-1";
const FILE = "README.md";

const roots: Root[] = [];
const containers: HTMLElement[] = [];

async function render(node: ReactNode): Promise<HTMLElement> {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  roots.push(root);
  containers.push(container);
  await act(async () => {
    root.render(node);
  });
  return container;
}

function seedOpenFile(closeNonce = 0) {
  useAppStore.setState({
    selectedWorkspaceId: WS,
    fileTabsByWorkspace: { [WS]: [FILE] },
    activeFileTabByWorkspace: { [WS]: FILE },
    fileRevealTargetByWorkspace: {},
    fileBuffers: {
      [fileBufferKey(WS, FILE)]: makeUnloadedBuffer(),
    },
    requestCloseFileTabNonceByWorkspace: { [WS]: closeNonce },
  });
}

beforeEach(() => {
  serviceMocks.loadDiffFiles.mockReset();
  serviceMocks.readAgentManagedFile.mockReset();
  serviceMocks.readWorkspaceFileBytes.mockReset();
  serviceMocks.readWorkspaceFileForViewer.mockReset();
  serviceMocks.writeWorkspaceFile.mockReset();
  serviceMocks.readWorkspaceFileForViewer.mockResolvedValue({
    content: "# README",
    is_binary: false,
    size_bytes: 8,
    truncated: false,
  });
  useAppStore.setState({
    selectedWorkspaceId: null,
    fileTabsByWorkspace: {},
    activeFileTabByWorkspace: {},
    fileRevealTargetByWorkspace: {},
    fileBuffers: {},
    requestCloseFileTabNonceByWorkspace: {},
  });
});

afterEach(async () => {
  for (const root of roots.splice(0).reverse()) {
    await act(async () => root.unmount());
  }
  for (const container of containers.splice(0)) container.remove();
  vi.restoreAllMocks();
});

describe("FileViewer close nonce handling", () => {
  it("does not consume a stale close nonce when reopening a file tab", async () => {
    seedOpenFile(1);

    await render(<FileViewer />);
    await act(async () => {
      await Promise.resolve();
    });

    const state = useAppStore.getState();
    expect(state.fileTabsByWorkspace[WS]).toEqual([FILE]);
    expect(state.activeFileTabByWorkspace[WS]).toBe(FILE);
  });

  it("closes the mounted file when the close nonce increments", async () => {
    seedOpenFile(1);

    await render(<FileViewer />);
    await act(async () => {
      useAppStore.setState({
        requestCloseFileTabNonceByWorkspace: { [WS]: 2 },
      });
    });

    const state = useAppStore.getState();
    expect(state.fileTabsByWorkspace[WS]).toEqual([]);
    expect(state.activeFileTabByWorkspace[WS]).toBeNull();
  });
});

describe("FileViewer pages", () => {
  const HTML = "docs/báo cáo.html";
  const buttons = (container: HTMLElement) =>
    [...container.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"));

  async function open(path: string, workspace: Partial<Workspace> = {}) {
    useAppStore.setState({
      selectedWorkspaceId: WS,
      workspaces: [{ id: WS, remote_connection_id: null, ...workspace } as Workspace],
    });
    useAppStore.getState().openFileTab(WS, path);
    const container = await render(<FileViewer onRename={() => {}} />);
    for (let i = 0; i < 5; i++) await act(async () => await Promise.resolve());
    return container;
  }

  it("opens a web page as one, and its source with the other button", async () => {
    const container = await open(HTML);
    const frame = container.querySelector("iframe")!;
    expect(frame.getAttribute("src")).toMatch(
      /^owlroom-page:\/\/localhost\/the-key\/-\/workspace-1\/docs\/b%C3%A1o%20c%C3%A1o\.html\?v=\d+$/,
    );
    // Without an origin it reaches nothing of the app.
    expect(frame.getAttribute("sandbox")).not.toContain("same-origin");

    // What Claude writes to it is shown.
    const { applyExternalFileChange } = useAppStore.getState();
    await act(async () => applyExternalFileChange(WS, HTML, "<p>new", 6, false));
    for (let i = 0; i < 3; i++) await act(async () => await Promise.resolve());
    expect(container.querySelector("iframe")!.getAttribute("src")).not.toBe(
      frame.getAttribute("src"),
    );

    const source = [...container.querySelectorAll("button")].find((b) =>
      b.getAttribute("data-tooltip")?.startsWith("file_tooltip_source"),
    )!;
    await act(async () => source.click());
    expect(container.querySelector("iframe")).toBeNull();
    expect(container.querySelector('[data-testid="monaco-editor"]')).not.toBeNull();
  });

  it("opens a line of a page in its source", async () => {
    useAppStore.getState().openFileTab(WS, "README.md");
    const preview = () => useAppStore.getState().fileBuffers[fileBufferKey(WS, "README.md")].preview;
    expect(preview()).toBe("preview");
    useAppStore.getState().openFileTab(WS, "README.md", { startLine: 4, endLine: 4 });
    expect(preview()).toBe("source");
  });

  it("shows a file of another machine to read, not to change", async () => {
    const container = await open("README.md", { remote_connection_id: "conn" });
    expect(container.textContent).toContain("README");
    expect(container.querySelector("h1")?.textContent).toBe("README");
    expect(buttons(container)).toContain("file_download");
    const changed = { ...useAppStore.getState().fileBuffers[fileBufferKey(WS, "README.md")] };
    await act(async () =>
      useAppStore.setState({
        fileBuffers: {
          [fileBufferKey(WS, "README.md")]: { ...changed, preview: "source", buffer: "x" },
        },
      }),
    );
    expect(buttons(container)).not.toContain("file_tooltip_save");
  });

  it("opens a file of another machine in the browser of this one", async () => {
    const label = "modals:files_menu_open_browser";
    serviceMocks.openRemoteFileInBrowser.mockResolvedValue(undefined);
    const container = await open("README.md", { remote_connection_id: "conn" });
    await act(async () => container.querySelector<HTMLElement>(`[aria-label="${label}"]`)!.click());
    expect(serviceMocks.openRemoteFileInBrowser).toHaveBeenCalledWith(WS, "README.md");
    expect(buttons(await open("README.md", {}))).not.toContain(label);
  });
});

describe("FileViewer agent-managed files", () => {
  const AGENT_FILE = "/Users/test/.claude/plans/sunny-otter.md";

  function seedOpenAgentFile() {
    useAppStore.setState({
      selectedWorkspaceId: WS,
      fileTabsByWorkspace: { [WS]: [AGENT_FILE] },
      activeFileTabByWorkspace: { [WS]: AGENT_FILE },
      fileRevealTargetByWorkspace: {},
      fileBuffers: {
        [fileBufferKey(WS, AGENT_FILE)]: makeUnloadedBuffer(),
      },
      requestCloseFileTabNonceByWorkspace: { [WS]: 0 },
    });
  }

  it("loads an agent-managed file via the allow-listed route", async () => {
    serviceMocks.readAgentManagedFile.mockResolvedValue({
      path: AGENT_FILE,
      content: "# Plan",
      is_binary: false,
      size_bytes: 6,
      truncated: false,
      is_symlink: false,
    });
    seedOpenAgentFile();

    const container = await render(<FileViewer />);
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    // Routed to the agent-file command, not the worktree file reader.
    expect(serviceMocks.readAgentManagedFile).toHaveBeenCalledWith(AGENT_FILE);
    expect(serviceMocks.readWorkspaceFileForViewer).not.toHaveBeenCalled();

    // Buffer loaded; the kind badge is rendered (mocked t() echoes the key).
    const buffer = useAppStore.getState().fileBuffers[
      fileBufferKey(WS, AGENT_FILE)
    ];
    expect(buffer?.loaded).toBe(true);
    expect(buffer?.baseline).toBe("# Plan");
    expect(container.textContent).toContain("agent_file_badge_plan");
  });
});
