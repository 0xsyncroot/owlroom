// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({ open: vi.fn(), redrawn: [] as (string | undefined)[] }));
vi.mock("../sessions/sessionActions", async (original) => ({
  ...(await original<typeof import("../sessions/sessionActions")>()),
  openSession: calls.open,
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: async () => null,
}));
vi.mock("./SidebarNav", () => ({ SidebarNav: () => null }));
vi.mock("./HelpMenu", () => ({ HelpMenu: () => null }));
vi.mock("./UsageFooterButton", () => ({ UsageFooterButton: () => null }));
vi.mock("../layout/UpdateBanner", () => ({ UpdateBanner: () => null }));
vi.mock("./RowGlyph", async (original) => {
  const { RowGlyph } = await original<typeof import("./RowGlyph")>();
  return {
    RowGlyph: (props: Parameters<typeof RowGlyph>[0]) => {
      calls.redrawn.push(props.signal(useAppStore.getState())?.sign);
      return <RowGlyph {...props} />;
    },
  };
});

import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { Repository } from "../../types/repository";
import { stepThroughSessions } from "../sessions/stepSessions";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { Sidebar } from "./Sidebar";
import { makeWorkspace } from "./sidebarTreeFixtures";

// It draws the whole sidebar in every test.
vi.setConfig({ testTimeout: 30_000 });

const ROW = 32;
const PANE = 640;
const PROJECTS = 5;
const EACH = 200;

const session = (id: string, workspace_id: string, over: Partial<ChatSession> = {}) =>
  ({ id, workspace_id, name: `Session ${id}`, name_edited: true, status: "Active", agent_status: "Idle", sort_order: 0, needs_attention: false, attention_kind: null, ...over }) as ChatSession;

const repos = Array.from(
  { length: PROJECTS },
  (_, p) => ({ id: `p${p}`, name: `Project ${p}`, path: `/p${p}`, path_valid: true, icon: null, remote_connection_id: null }) as unknown as Repository,
);
const workspaces = repos.flatMap(({ id }) =>
  Array.from({ length: EACH }, (_, i) =>
    makeWorkspace(`${id}-${i}`, { repository_id: id, sort_order: i, created_at: new Date(1e12 + i).toISOString() }),
  ),
);

// happy-dom has no layout: every row is ROW high, a space as high as it says.
let scrollTop = 0;
const BLOCKS = "[data-sidebar-row], [data-row-space]";
const heightOf = (block: HTMLElement) =>
  block.dataset.rowSpace === undefined ? ROW : parseFloat(block.style.height);
beforeEach(() => {
  scrollTop = 0;
  calls.redrawn.length = 0;
  calls.open.mockReset();
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const tree = this.closest<HTMLElement>('[role="tree"]');
    if (!tree || tree === this) return new DOMRect(0, 0, 300, PANE);
    const blocks = [...tree.querySelectorAll<HTMLElement>(BLOCKS)];
    const first = blocks.findIndex((block) => this.contains(block));
    let end = first;
    while (end < blocks.length && this.contains(blocks[end])) end += 1;
    const sum = (some: HTMLElement[]) => some.reduce((all, block) => all + heightOf(block), 0);
    const top = sum(blocks.slice(0, first)) - scrollTop;
    const height = sum(blocks.slice(first, end));
    return new DOMRect(0, top, 300, height);
  });
  useAppStore.setState({
    repositories: repos,
    workspaces,
    sessionsByWorkspace: Object.fromEntries(workspaces.map((ws) => [ws.id, [session(`s-${ws.id}`, ws.id)]])),
    sidebarGroupBy: "project",
    sidebarRepoFilter: "all",
    repoCollapsed: {},
    sessionFolds: {},
    selectedWorkspaceId: null,
    renamingSession: null,
    rowMenu: null,
    manualWorkspaceOrderByRepo: Object.fromEntries(repos.map((r) => [r.id, "manual" as const])),
  });
});
afterEach(async () => {
  await cleanupUi();
  vi.restoreAllMocks();
});

async function show() {
  const { container } = await renderUi(
    <>
      <style>{'[role="tree"] { overflow-y: auto; }'}</style>
      <Sidebar />
    </>,
  );
  const tree = container.querySelector<HTMLElement>('[role="tree"]')!;
  return tree;
}
const ids = (tree: ParentNode) =>
  [...tree.querySelectorAll<HTMLElement>("[data-session-row]")].map((r) => r.dataset.workspaceId!);
const rowOf = (tree: ParentNode, id: string) =>
  tree.querySelector<HTMLElement>(`[data-session-row][data-workspace-id="${id}"]`);
const scrollTo = (tree: HTMLElement, top: number) =>
  actUi(() => {
    scrollTop = top;
    tree.dispatchEvent(new Event("scroll"));
  });
const press = (key: string) =>
  actUi(() => {
    document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  });
const focused = () => (document.activeElement as HTMLElement).dataset.workspaceId;
/** Longer than background changes wait. */
const beat = () => actUi(() => new Promise((done) => setTimeout(done, 300)));

describe("Sidebar with 1,000 sessions", () => {
  it("has only the rows in sight, at their place, with every project's name", async () => {
    const tree = await show();
    expect(ids(tree)[0]).toBe("p0-0");
    expect(ids(tree).length).toBeLessThanOrEqual(40);

    // 100 rows into the fourth project.
    await scrollTo(tree, (3 * (EACH + 1) + 1 + 100) * ROW);
    const shown = ids(tree);
    expect(shown.length).toBeLessThanOrEqual(48);
    for (let i = 100; i < 120; i += 1) expect(shown).toContain(`p3-${i}`);
    expect(rowOf(tree, "p3-100")!.getBoundingClientRect().top).toBe(0);
    expect(tree.querySelectorAll('[aria-level="1"]').length).toBe(PROJECTS);
    const height = [...tree.querySelectorAll<HTMLElement>(BLOCKS)].reduce((sum, b) => sum + heightOf(b), 0);
    expect(height).toBe(PROJECTS * (EACH + 1) * ROW);
  });

  it("tells a screen reader where a row is among all of its project", async () => {
    const tree = await show();
    await scrollTo(tree, 100 * ROW);
    const row = rowOf(tree, "p0-105")!;
    expect(["level", "posinset", "setsize"].map((a) => row.getAttribute(`aria-${a}`))).toEqual(["2", "106", "200"]);
  });

  it("redraws the row of a session that changes, and no other", async () => {
    const tree = await show();
    await beat();
    calls.redrawn.length = 0;
    const change = (id: string) =>
      actUi(() =>
        useAppStore.setState((s) => ({
          workspaces: s.workspaces.map((w) => (w.id === id ? { ...w, agent_status: "Running" as const } : w)),
          sessionsByWorkspace: { ...s.sessionsByWorkspace, [id]: [session(`s-${id}`, id, { agent_status: "Running" })] },
        })),
      );
    await change("p0-3");
    await beat();
    expect(new Set(calls.redrawn)).toEqual(new Set(["running"]));
    calls.redrawn.length = 0;
    await change("p4-150");
    await beat();
    expect(calls.redrawn).toEqual([]);
    expect(rowOf(tree, "p4-150")).toBeNull();
  });

  it("goes on with the arrow keys from a row that was scrolled away", async () => {
    const tree = await show();
    await actUi(() => rowOf(tree, "p0-2")!.focus());
    await scrollTo(tree, 600 * ROW);
    expect(focused()).toBe("p0-2");
    await press("ArrowDown");
    expect(focused()).toBe("p0-3");
    await scrollTo(tree, 0);
    await press("End");
    expect(focused()).toBe(`p4-${EACH - 1}`);
    await press("ArrowUp");
    expect(focused()).toBe(`p4-${EACH - 2}`);
    await press("ArrowLeft");
    expect((document.activeElement as HTMLElement).textContent).toContain("Project 4");
    // The last session of the project above is far out of sight.
    await press("ArrowUp");
    expect(focused()).toBe(`p3-${EACH - 1}`);
    await press("Home");
    expect((document.activeElement as HTMLElement).textContent).toContain("Project 0");
  });

  it("steps to the session next to the open one, wherever the list is", async () => {
    useAppStore.setState({ selectedWorkspaceId: "p2-50" });
    await show();
    await actUi(() => stepThroughSessions("next"));
    expect(calls.open).toHaveBeenLastCalledWith("p2-51", "s-p2-51");
    await actUi(() => stepThroughSessions("prev"));
    expect(calls.open).toHaveBeenLastCalledWith("p2-49", "s-p2-49");
  });

  it("keeps the row that is named or dragged while the list scrolls", async () => {
    const tree = await show();
    await actUi(() => useAppStore.setState({ renamingSession: { id: "s-p0-1", place: "sidebar" } }));
    const field = tree.querySelector("input")!;
    await scrollTo(tree, 600 * ROW);
    expect(tree.querySelector("input")).toBe(field);
    await actUi(() => useAppStore.setState({ renamingSession: null }));

    await scrollTo(tree, 0);
    const row = rowOf(tree, "p0-5")!;
    row.setPointerCapture = () => {};
    const point = (type: string, clientY: number) =>
      actUi(() => {
        row.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1, button: 0, clientX: 9, clientY }));
      });
    await point("pointerdown", 200);
    await point("pointermove", 230);
    await scrollTo(tree, 600 * ROW);
    expect(rowOf(tree, "p0-5")).toBe(row);
    await point("pointercancel", 230);
  });

  it("draws only the nested sessions in sight, too", async () => {
    const nested = Array.from({ length: 300 }, (_, i) => session(`n${i}`, "p0-0", { parent_session_id: "s-p0-0" }));
    useAppStore.setState((s) => ({
      sessionsByWorkspace: { ...s.sessionsByWorkspace, "p0-0": [session("s-p0-0", "p0-0"), ...nested] },
    }));
    const tree = await show();
    await scrollTo(tree, 200 * ROW);
    const rows = [...tree.querySelectorAll<HTMLElement>("[data-nested-session]")];
    expect(rows.length).toBeLessThanOrEqual(48);
    const row = rows.find((r) => r.dataset.nestedSession === "n205")!;
    expect(["level", "posinset", "setsize"].map((a) => row.getAttribute(`aria-${a}`))).toEqual(["3", "206", "300"]);
    await actUi(() => row.focus());
    await press("ArrowLeft");
    expect((document.activeElement as HTMLElement).dataset.sessionRow).toBe("s-p0-0");
  });
});
