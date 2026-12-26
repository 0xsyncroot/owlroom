// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { RemoteConnectionInfo } from "../../types/remote";
import type { Repository } from "../../types/repository";
import { makeEntry } from "../claude-session/testing";
import { RemoteSections } from "../sidebar/RemoteSections";
import { useSidebarKeys } from "../sidebar/useSidebarKeys";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { ThisMachine } from "./MachineGroup";

vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: vi.fn(async (_command: string, args?: { method?: string }) =>
    args?.method === "list_team"
      ? [{ id: "h", name: "Hung", role: "", color: 0, is_host: true, is_you: false, sessions: [] }]
      : null,
  ),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const machine = (id: string, name: string) => ({ id, name, host: name, port: 1 }) as RemoteConnectionInfo;
const there = (id: string, repo: string) => ({
  ...makeWorkspace(id),
  repository_id: repo,
  remote_connection_id: "m1",
});

const repo = (id: string) =>
  ({ id, name: id, path: `/${id}`, icon: null, sort_order: 0, remote_connection_id: "m1" }) as Repository;

let box: HTMLElement;
let root: Root;
const rows = () => [...box.querySelectorAll<HTMLElement>("[data-sidebar-row]")];
const header = (name: string) => rows().find((row) => row.textContent?.includes(name) && row.getAttribute("aria-level") === "1")!;
const group = (id: string) => box.querySelector<HTMLElement>(`[data-machine="${id}"]`)!;

function List() {
  return (
    <div role="tree" {...useSidebarKeys()}>
      <ThisMachine onContextMenu={() => {}}>
        <p>own rows</p>
      </ThisMachine>
      <RemoteSections rowsAbove={0} />
    </div>
  );
}
const show = () => act(async () => root.render(<List />));

beforeEach(() => {
  useAppStore.setState({
    remoteConnections: [machine("m1", "DESKTOP-7F3K2"), machine("m2", "BUILD-PC")],
    activeRemoteIds: ["m1"],
    reconnectingRemoteIds: [],
    discoveredServers: [],
    machineFolds: {},
    repoCollapsed: {},
    selectedWorkspaceId: null,
    claudeTeams: {},
    repositories: [
      repo("r1"),
      repo("r2"),
    ],
    workspaces: [there("a", "r1"), there("b", "r2")],
    sessionsByWorkspace: {},
    claudeSessions: {
      s1: makeEntry({ chat_session_id: "s1", workspace_id: "a", connectionId: "m1", state: "idle", waiting: null }),
    },
  });
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
});

describe("the session list by machine", () => {
  it("says how long the way to a connected machine takes", async () => {
    useAppStore.setState({ remoteLatency: {} });
    await show();
    expect(header("DESKTOP-7F3K2").textContent).not.toContain("ms");
    act(() => useAppStore.getState().setRemoteLatency("m1", 24));
    expect(header("DESKTOP-7F3K2").textContent).toContain("24 ms");
    act(() => useAppStore.getState().setRemoteLatency("m1", 0));
    expect(header("DESKTOP-7F3K2").textContent).toContain("<1 ms");

    // What was measured before says nothing about the next connection.
    act(() => useAppStore.getState().removeActiveRemoteId("m1"));
    expect(header("DESKTOP-7F3K2").textContent).not.toContain("ms");
    act(() => useAppStore.getState().addActiveRemoteId("m1"));
    expect(header("DESKTOP-7F3K2").textContent).not.toContain("ms");
  });

  it("has no groups while no machine is paired", async () => {
    useAppStore.setState({ remoteConnections: [] });
    await show();
    expect(box.querySelector("[data-machine]")).toBeNull();
    expect(box.textContent).toBe("own rows");
  });

  it("names each machine and its person, and says which one is away", async () => {
    await show();
    expect(rows().filter((row) => row.getAttribute("aria-level") === "1").map((row) => row.textContent)).toEqual([
      "This machine",
      expect.stringContaining("Hung · DESKTOP-7F3K2"),
      "BUILD-PCOffline",
    ]);
    // A row of a machine hangs one deeper than a row of a list without them.
    expect(rows().find((row) => row.textContent?.includes("r1"))?.getAttribute("aria-level")).toBe("2");
  });

  it("folds with a click and with the arrow keys", async () => {
    await show();
    await act(async () => header("DESKTOP").click());
    expect(group("m1").querySelectorAll("[data-sidebar-row]")).toHaveLength(1);
    expect(header("DESKTOP").getAttribute("aria-expanded")).toBe("false");
    const key = (name: string) =>
      act(async () => {
        header("DESKTOP").dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
      });
    header("DESKTOP").focus();
    await key("ArrowRight");
    expect(header("DESKTOP").getAttribute("aria-expanded")).toBe("true");
    await key("ArrowLeft");
    expect(header("DESKTOP").getAttribute("aria-expanded")).toBe("false");
  });

  it("puts what isn't shared with the person behind one line", async () => {
    await show();
    expect(group("m1").textContent).toContain("1 not shared with you");
    expect(group("m1").querySelector('[data-workspace-id="b"]')).toBeNull();
    const more = [...group("m1").querySelectorAll("button")].find((b) => b.textContent === "Show")!;
    await act(async () => more.click());
    expect(group("m1").querySelector('[data-workspace-id="b"]')).not.toBeNull();
    expect(more.textContent).toBe("Hide");
  });

  it("brings the opened session into sight in the group it is in", async () => {
    const seen: (string | undefined)[] = [];
    Element.prototype.scrollIntoView = function (this: HTMLElement) {
      seen.push(this.closest<HTMLElement>("[data-machine]")?.dataset.machine);
    };
    await show();
    await act(async () => {
      useAppStore.setState({ selectedWorkspaceId: "a" });
      await new Promise((done) => requestAnimationFrame(done));
    });
    expect(seen).toEqual(["m1"]);
  });
});
