// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const actions = vi.hoisted(() => ({
  connectRemoteConnection: vi.fn(),
  dropConnectionState: vi.fn(),
  isCertificateMismatch: (e: unknown) => String(e).includes("fingerprint mismatch"),
  needsRepair: (e: unknown) =>
    /fingerprint mismatch|Authentication failed/.test(String(e)),
  resyncActiveConnection: vi.fn(),
  wasDisconnectedByUser: vi.fn(() => false),
}));
vi.mock("../components/sidebar/remoteConnectionActions", () => actions);

const heard = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, hear: (event: { payload: unknown }) => void) => {
    heard.set(name, hear);
    return () => heard.delete(name);
  },
}));
vi.mock("../services/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../services/tauri")>()),
  listRemoteConnections: async () => [],
  listActiveRemoteConnections: async () => [],
}));
vi.mock("react-i18next", () => ({ useTranslation: () => ({ t: String }) }));

import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { useAppStore } from "../stores/useAppStore";
import {
  RECONNECT_DELAYS_MS,
  scheduleReconnect,
  useRemoteConnectionLifecycle,
} from "./useRemoteConnectionLifecycle";
import type { TFunction } from "i18next";

const t = ((key: string) => key) as unknown as TFunction<"sidebar">;
const conn = {
  id: "c1",
  name: "Box",
  host: "box.local",
  port: 7683,
  session_token: null,
  cert_fingerprint: "ff",
  auto_connect: true,
  created_at: "",
};

describe("useRemoteConnectionLifecycle", () => {
  it("keeps how long the way to each machine takes", async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    useAppStore.setState({ remoteLatency: {} });
    const Host = () => {
      useRemoteConnectionLifecycle();
      return null;
    };
    const root = createRoot(document.createElement("div"));
    await act(async () => root.render(createElement(Host)));
    heard.get("remote-latency")?.({ payload: { connection_id: "c1", ms: 24 } });
    expect(useAppStore.getState().remoteLatency).toEqual({ c1: 24 });
    await act(async () => root.unmount());
    expect(heard.size).toBe(0);
  });
});

describe("scheduleReconnect", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    actions.connectRemoteConnection.mockReset();
    useAppStore.setState({
      remoteConnections: [conn],
      activeRemoteIds: [],
      reconnectingRemoteIds: [],
    });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("backs off between failed attempts and stops once connected", async () => {
    actions.connectRemoteConnection
      .mockRejectedValueOnce(new Error("offline"))
      .mockResolvedValueOnce(true);

    scheduleReconnect("c1", t, { announce: false });
    expect(useAppStore.getState().reconnectingRemoteIds).toEqual(["c1"]);

    await vi.advanceTimersByTimeAsync(RECONNECT_DELAYS_MS[0]);
    expect(actions.connectRemoteConnection).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(RECONNECT_DELAYS_MS[1] - 1);
    expect(actions.connectRemoteConnection).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(actions.connectRemoteConnection).toHaveBeenCalledTimes(2);
    expect(useAppStore.getState().reconnectingRemoteIds).toEqual([]);
  });

  it("gives up when the server's certificate changed", async () => {
    actions.connectRemoteConnection.mockRejectedValue(
      new Error("Certificate fingerprint mismatch!"),
    );
    scheduleReconnect("c1", t, { announce: false });
    await vi.advanceTimersByTimeAsync(60_000);
    expect(actions.connectRemoteConnection).toHaveBeenCalledTimes(1);
    expect(useAppStore.getState().reconnectingRemoteIds).toEqual([]);
  });

  it("gives up when the server no longer accepts this device", async () => {
    const addToast = vi.fn();
    useAppStore.setState({ addToast });
    actions.connectRemoteConnection.mockRejectedValue(
      new Error("Authentication failed (1/3)"),
    );
    scheduleReconnect("c1", t, { announce: false });
    await vi.advanceTimersByTimeAsync(60_000);
    expect(actions.connectRemoteConnection).toHaveBeenCalledTimes(1);
    expect(useAppStore.getState().reconnectingRemoteIds).toEqual([]);
    expect(addToast).toHaveBeenCalledWith("remote_needs_repair");
  });

  it("does nothing for a connection the user removed", async () => {
    scheduleReconnect("c1", t, { announce: false });
    useAppStore.setState({ remoteConnections: [] });
    await vi.advanceTimersByTimeAsync(RECONNECT_DELAYS_MS[0]);
    expect(actions.connectRemoteConnection).not.toHaveBeenCalled();
  });
});
