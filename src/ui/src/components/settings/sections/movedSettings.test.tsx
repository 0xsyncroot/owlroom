// @vitest-environment happy-dom

import { act, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const db = vi.hoisted(() => new Map<string, string>());

vi.mock("../../../services/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../services/tauri")>()),
  getAppSetting: vi.fn((key: string) => Promise.resolve(db.get(key) ?? null)),
  setAppSetting: vi.fn((key: string, value: string) => {
    db.set(key, value);
    return Promise.resolve();
  }),
}));

vi.mock("react-i18next", () => ({
  initReactI18next: { type: "3rdParty", init: () => undefined },
  useTranslation: () => ({ t: (key: string) => key }),
}));

import { setAppSetting } from "../../../services/tauri";
import { useAppStore } from "../../../stores/useAppStore";
import { cleanupUi, renderUi } from "../../ui/test-render";
import { ArchiveOnMergeSetting } from "./ArchiveOnMergeSetting";
import { CheckpointRetentionSetting } from "./CheckpointRetentionSetting";
import { CoclaudeTerminalSetting } from "./CoclaudeTerminalSetting";
import { TrayIconSetting } from "./TrayIconSetting";

const render = async (node: ReactNode) => (await renderUi(node)).container;
const toggle = (c: HTMLElement) => {
  const el = c.querySelector<HTMLButtonElement>('[role="switch"]');
  if (!el) throw new Error("Expected a switch");
  return el;
};
const reset = (c: HTMLElement) =>
  act(async () => c.querySelector<HTMLButtonElement>('[aria-label="row_reset_aria"]')?.click());

// Rows that stood on other pages before: same keys, loading, saving, errors,
// "Modified" and reset.
describe("settings that moved to another page", () => {
  beforeEach(() => {
    db.clear();
    vi.clearAllMocks();
    useAppStore.setState({ claudetteTerminalEnabled: true });
  });
  afterEach(cleanupUi);

  it("archive on merge: loads, resets, and switches back when saving fails", async () => {
    db.set("archive_on_merge", "true");
    const c = await render(<ArchiveOnMergeSetting />);
    expect(toggle(c).getAttribute("aria-checked")).toBe("true");
    expect(c.textContent).toContain("row_modified");
    await reset(c);
    expect(setAppSetting).toHaveBeenCalledWith("archive_on_merge", "false");
    expect(c.textContent).not.toContain("row_modified");

    vi.mocked(setAppSetting).mockRejectedValueOnce("database is locked");
    await act(async () => toggle(c).click());
    expect(toggle(c).getAttribute("aria-checked")).toBe("false");
    expect(c.querySelector('[role="alert"]')?.textContent).toBe("database is locked");
  });

  it("Coclaude terminal: saves, updates the app at once, and switches back on failure", async () => {
    const c = await render(<CoclaudeTerminalSetting />);
    await act(async () => toggle(c).click());
    expect(setAppSetting).toHaveBeenCalledWith("claudette_terminal_enabled", "false");
    expect(useAppStore.getState().claudetteTerminalEnabled).toBe(false);
    vi.mocked(setAppSetting).mockRejectedValueOnce("database is locked");
    await reset(c);
    expect(useAppStore.getState().claudetteTerminalEnabled).toBe(false);
    expect(c.querySelector('[role="alert"]')?.textContent).toBe("database is locked");
  });

  it("tray icon: is off, with the reason, while the tray itself is off", async () => {
    db.set("tray_enabled", "false");
    const c = await render(<TrayIconSetting />);
    expect(c.textContent).toContain("general_tray_icon_style_off");
    expect(c.querySelector("select")?.disabled).toBe(true);
  });

  it("tray icon: loads and saves the style", async () => {
    db.set("tray_icon_style", "color");
    const c = await render(<TrayIconSetting />);
    const select = c.querySelector("select");
    if (!select) throw new Error("Expected the style choice");
    expect(select.value).toBe("color");
    await act(async () => {
      select.value = "light";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(setAppSetting).toHaveBeenCalledWith("tray_icon_style", "light");
  });

  it("file checkpoints: loads a stored value within its limits and resets to 50", async () => {
    db.set("checkpoint_retention_count", "5000");
    const c = await render(<CheckpointRetentionSetting />);
    const input = c.querySelector("input");
    expect(input?.value).toBe("1000");
    await reset(c);
    expect(setAppSetting).toHaveBeenCalledWith("checkpoint_retention_count", "50");
    expect(input?.value).toBe("50");
  });
});
