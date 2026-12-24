// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { actUi, cleanupUi, renderUi } from "../components/ui/test-render";
import { useAppStore } from "../stores/useAppStore";
import { useRightSidebarRoom } from "./useRightSidebarRoom";

let room: { matches: boolean; tell: () => void };

beforeEach(() => {
  const listeners = new Set<() => void>();
  room = { matches: false, tell: () => listeners.forEach((listener) => listener()) };
  vi.stubGlobal("matchMedia", () => ({
    get matches() {
      return room.matches;
    },
    addEventListener: (_: string, listener: () => void) => listeners.add(listener),
    removeEventListener: (_: string, listener: () => void) => listeners.delete(listener),
  }));
  useAppStore.setState({ rightSidebarVisible: false, rightSidebarChosen: false });
});

afterEach(async () => {
  await cleanupUi();
  vi.unstubAllGlobals();
});

function Host() {
  useRightSidebarRoom();
  return null;
}
const widen = (matches: boolean) =>
  actUi(() => {
    room.matches = matches;
    room.tell();
  });

it("opens and closes the panel with the window until somebody does it by hand", async () => {
  await renderUi(<Host />);
  await widen(true);
  expect(useAppStore.getState().rightSidebarVisible).toBe(true);
  await widen(false);
  expect(useAppStore.getState().rightSidebarVisible).toBe(false);
  await widen(true);
  useAppStore.getState().toggleRightSidebar();
  await widen(false);
  await widen(true);
  expect(useAppStore.getState().rightSidebarVisible).toBe(false);
});
