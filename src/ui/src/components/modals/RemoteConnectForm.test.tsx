// @vitest-environment happy-dom
import { act, type FunctionComponent } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import { AddRemoteModal } from "./AddRemoteModal";
import { PairRemoteModal } from "./PairRemoteModal";

const mocks = vi.hoisted(() => ({
  log: [] as unknown[][],
  get: vi.fn(),
  setFails: false,
  connectFails: null as string | null,
}));
vi.mock("../../services/tauri/claudeSession", async (original) => ({
  ...(await original<typeof import("../../services/tauri/claudeSession")>()),
  getCoworkIdentity: mocks.get,
  setCoworkIdentity: async (...args: unknown[]) => {
    mocks.log.push(["name", ...args]);
    if (mocks.setFails) throw new Error("no");
    return { name: args[0], role: args[1], machine_name: "MINH-PC" };
  },
}));
vi.mock("../../services/tauri", async (original) => ({
  ...(await original<typeof import("../../services/tauri")>()),
  addRemoteConnection: async (...args: unknown[]) => {
    mocks.log.push(["add", ...args]);
    if (mocks.connectFails) throw mocks.connectFails;
  },
}));
vi.mock("../sidebar/remoteConnectionActions", () => ({
  adoptPairResult: () => {},
  pairRemoteServer: async (...args: unknown[]) => void mocks.log.push(["pair", ...args]),
}));

const ADDRESS = "claudette://h:1/t";

describe("connecting to a machine", () => {
  let root: Root;
  const field = (label: string) => {
    const el = [...document.querySelectorAll("label")].find((l) => l.textContent === label);
    return document.getElementById(el?.htmlFor ?? "") as HTMLInputElement;
  };
  const fill = (label: string, value: string) =>
    act(async () => {
      const input = field(label);
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
  const show = (Modal: FunctionComponent) => act(async () => root.render(<Modal />));
  const submit = () => act(async () => document.querySelector("form")?.requestSubmit());

  beforeEach(() => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.spyOn(console, "error").mockImplementation(() => {});
    mocks.log.length = 0;
    mocks.setFails = false;
    mocks.connectFails = null;
    mocks.get.mockReset().mockResolvedValue({ name: "MINH-PC", role: "", machine_name: "MINH-PC" });
    useAppStore.setState({
      coworkIdentity: null,
      activeModal: "addRemote",
      modalData: { host: "10.0.0.8", port: 7683, name: "BUILD-PC" },
    });
    root = createRoot(document.createElement("div"));
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("suggests the machine's name, previews, and saves before it pairs", async () => {
    await show(PairRemoteModal);
    expect(field("Your name").value).toBe("MINH-PC");
    expect(document.body.textContent).toContain("Others see you as MINH-PC");
    await fill("Your name", " Mai ");
    await fill("Your role (optional)", "BA");
    expect(document.body.textContent).toContain("Others see you as Mai - BA");
    await submit();
    expect(mocks.log).toEqual([]);
    await fill("Pairing token", " token ");
    await submit();
    expect(mocks.log).toEqual([
      ["name", "Mai", "BA"],
      ["pair", "10.0.0.8", 7683, "token", undefined],
    ]);
    expect(useAppStore.getState().coworkIdentity?.name).toBe("Mai");
    expect(useAppStore.getState().activeModal).toBeNull();
  });

  it("uses the machine's name for an empty one", async () => {
    await show(AddRemoteModal);
    await fill("Your name", "  ");
    await fill("Connection string", ADDRESS);
    await submit();
    expect(mocks.log).toEqual([["name", "MINH-PC", ""], ["add", ADDRESS]]);
  });

  it("saves nothing when the name was left alone", async () => {
    await show(AddRemoteModal);
    await fill("Connection string", ADDRESS);
    await submit();
    expect(mocks.log).toEqual([["add", ADDRESS]]);
  });

  it("connects even when the name can't be loaded or saved", async () => {
    mocks.get.mockRejectedValue(new Error("no"));
    mocks.setFails = true;
    await show(AddRemoteModal);
    await fill("Your name", "An");
    await fill("Connection string", ADDRESS);
    await submit();
    expect(mocks.log.at(-1)).toEqual(["add", ADDRESS]);
  });

  it("keeps what was typed when connecting fails, to try again", async () => {
    mocks.connectFails = "Could not reach h:1";
    await show(AddRemoteModal);
    await fill("Connection string", ADDRESS);
    await submit();
    expect(document.querySelector('[role="alert"]')?.textContent).toBe("Could not reach h:1");
    expect(field("Connection string").value).toBe(ADDRESS);
    mocks.connectFails = null;
    await submit();
    expect(useAppStore.getState().activeModal).toBeNull();
  });
});
