// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import { FilePane } from "./FilePane";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));
vi.mock("../chat/SessionTabs", () => ({ SessionTabs: () => <div /> }));
vi.mock("./FileViewer", () => ({ FileViewer: () => <div data-testid="viewer" /> }));
vi.mock("../diff/ChangesView", () => ({ ChangesView: () => <div data-testid="changes" /> }));

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean })
  .IS_REACT_ACT_ENVIRONMENT = true;

const WS = "w1";
let root: Root;
let container: HTMLElement;
let centerWidth: number;

const pane = () => container.querySelector<HTMLElement>("[data-layout]")!;
const button = (name: string) =>
  [...container.querySelectorAll("button")].find(
    (b) => b.getAttribute("aria-label") === name || b.textContent === name,
  );
const active = () => useAppStore.getState().activeFileTabByWorkspace[WS] ?? null;
const press = (name: string) => act(async () => button(name)!.click());

async function show() {
  await act(async () => {
    root.render(
      <>
        <div data-testid="center" />
        <FilePane workspaceId={WS} />
        <div data-testid="handle" />
        <div data-testid="right" />
      </>,
    );
  });
}

beforeEach(() => {
  centerWidth = 1200;
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    if (this.dataset.testid === "center") return centerWidth;
    return this.dataset.testid === "right" ? 300 : 0;
  });
  useAppStore.setState({
    fileTabsByWorkspace: { [WS]: ["a.md"] },
    activeFileTabByWorkspace: { [WS]: "a.md" },
    selectedSessionIdByWorkspaceId: { [WS]: "s1" },
    filePaneFull: false,
    diffSelectedFile: null,
  });
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.restoreAllMocks();
});

it("stands beside the chat, covers it, and gives it back", async () => {
  await show();
  const center = container.querySelector('[data-testid="center"]')!;
  expect(pane().dataset.layout).toBe("side");
  expect(center.hasAttribute("inert")).toBe(false);

  await press("file_expand");
  expect(pane().dataset.layout).toBe("full");
  expect(center.hasAttribute("inert")).toBe(true);
  expect(button("file_expand")).toBeUndefined();

  await press("file_show_session");
  expect(pane().dataset.layout).toBe("side");
  expect(center.hasAttribute("inert")).toBe(false);
  expect(active()).toBe("a.md");
});

it("covers the column on the right, too, when it is full", async () => {
  await show();
  const others = ["center", "handle", "right"].map(
    (name) => container.querySelector(`[data-testid="${name}"]`)!,
  );
  const reachable = () => others.map((other) => !other.hasAttribute("inert"));
  expect(reachable()).toEqual([true, true, true]);
  await press("file_expand");
  expect(reachable()).toEqual([false, false, false]);
  await press("file_show_session");
  expect(reachable()).toEqual([true, true, true]);
});

it("shows the changes while no file is open, and hides both", async () => {
  await show();
  const shows = (what: string) => container.querySelector(`[data-testid="${what}"]`) !== null;
  await act(async () => useAppStore.setState({ diffSelectedFile: "a.ts" }));
  expect([shows("viewer"), shows("changes")]).toEqual([true, false]);
  await act(async () => useAppStore.setState({ activeFileTabByWorkspace: { [WS]: null } }));
  expect([shows("viewer"), shows("changes")]).toEqual([false, true]);
  await press("file_hide");
  expect(useAppStore.getState().diffSelectedFile).toBeNull();
});

it("goes back to the chat in a window too narrow for both", async () => {
  centerWidth = 600;
  await show();
  expect(pane().dataset.layout).toBe("full");
  await press("file_show_session");
  expect(active()).toBeNull();
  expect(useAppStore.getState().fileTabsByWorkspace[WS]).toEqual(["a.md"]);
});

it("makes room for the session that is picked", async () => {
  await show();
  await press("file_expand");
  await act(async () =>
    useAppStore.setState({ selectedSessionIdByWorkspaceId: { [WS]: "s2" } }),
  );
  expect(pane().dataset.layout).toBe("side");
  await press("file_hide");
  expect(active()).toBeNull();
});
