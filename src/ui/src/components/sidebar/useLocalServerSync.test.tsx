// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import i18n from "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import { cleanupUi, renderUi } from "../ui/test-render";
import { useLocalServerSync } from "./useLocalServerSync";

const host = vi.hoisted(() => ({
  tell: null as ((event: { payload: unknown }) => void) | null,
  status: { running: false, connection_string: null as string | null },
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, on: (event: { payload: unknown }) => void) => {
    if (name === "local-server-changed") host.tell = on;
    return () => {
      host.tell = null;
    };
  },
}));
vi.mock("../../services/tauri/localServer", () => ({ getLocalServerStatus: async () => host.status }));

const addToast = vi.fn();

function App() {
  useLocalServerSync();
  return null;
}

const shared = () => {
  const { localServerRunning, localServerConnectionString } = useAppStore.getState();
  return [localServerRunning, localServerConnectionString];
};
const tell = (payload: unknown) => act(async () => host.tell?.({ payload }));

beforeEach(async () => {
  await i18n.loadNamespaces("sidebar");
  host.status = { running: false, connection_string: null };
  useAppStore.setState({ addToast, localServerRunning: false, localServerConnectionString: null });
});
afterEach(async () => {
  await cleanupUi();
  vi.clearAllMocks();
  useAppStore.setState({ localServerRunning: false, localServerConnectionString: null });
});

it("shows that this machine is shared already", async () => {
  host.status = { running: true, connection_string: "owlroom://here" };
  await renderUi(<App />);
  expect(shared()).toEqual([true, "owlroom://here"]);
});

it("follows when sharing begins again a little after the start", async () => {
  await renderUi(<App />);
  expect(shared()).toEqual([false, null]);
  await tell({ running: true, connection_string: "owlroom://here", error: null });
  expect(shared()).toEqual([true, "owlroom://here"]);
  expect(addToast).not.toHaveBeenCalled();
  await cleanupUi();
  expect(host.tell).toBeNull();
});

it("says so when this machine could not be shared again", async () => {
  await renderUi(<App />);
  await tell({ running: false, connection_string: null, error: "the port is in use" });
  expect(shared()).toEqual([false, null]);
  expect(addToast).toHaveBeenCalledWith("Couldn't start sharing: the port is in use");
});
